#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    clippy::float_cmp,
    reason = "cxx-qt generates unsafe FFI glue that boxes and compares, and takes no attribute on the bridge"
)]

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, camera, READ, WRITE = set_camera, NOTIFY)]
        #[qproperty(QString, day, READ, WRITE = set_day, NOTIFY)]
        #[qproperty(QVariant, days)]
        #[qproperty(i32, recorded)]
        #[qproperty(i32, all)]
        #[qproperty(QVariant, hours)]
        #[qproperty(f64, seconds)]
        #[qproperty(f64, events)]
        #[qproperty(f64, objects)]
        #[qproperty(f64, motion)]
        #[qproperty(bool, loading)]
        #[qproperty(QString, error)]
        type RecordedTime = super::RecordedTimeRust;

        #[cxx_name = "setCamera"]
        fn set_camera(self: Pin<&mut Self>, value: QString);
        #[cxx_name = "setDay"]
        fn set_day(self: Pin<&mut Self>, value: QString);

        #[qinvokable]
        fn refresh(self: Pin<&mut Self>);
    }

    impl cxx_qt::Threading for RecordedTime {}
    impl cxx_qt::Initialize for RecordedTime {}
}

use crate::client_object::{http, success};
use crate::variant::to_variant;
use crate::{frigate, recorded};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QVariant};
use serde_json::Value;

#[derive(Default)]
pub struct RecordedTimeRust {
    camera: QString,
    day: QString,
    days: QVariant,
    recorded: i32,
    all: i32,
    hours: QVariant,
    seconds: f64,
    events: f64,
    objects: f64,
    motion: f64,
    loading: bool,
    error: QString,
    summary_of_every_day: Value,
    latest_request: u64,
}

fn get(path: &str) -> Result<Value, String> {
    let (status, text) = http("GET", path, None);
    if success(status) {
        serde_json::from_str(&text).map_err(|e| e.to_string())
    } else {
        Err(frigate::error_message(&text))
    }
}

fn count(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

impl cxx_qt::Initialize for qobject::RecordedTime {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut()
            .set_days(to_variant(&Value::Array(Vec::new())));
        self.show_day();
    }
}

impl qobject::RecordedTime {
    pub fn set_camera(mut self: Pin<&mut Self>, value: QString) {
        if self.camera != value {
            let mut r = self.as_mut().rust_mut();
            r.camera = value;
            r.summary_of_every_day = Value::Null;
            self.as_mut().camera_changed();
            self.as_mut().show_day();
            self.refresh();
        }
    }

    pub fn set_day(mut self: Pin<&mut Self>, value: QString) {
        if self.day != value {
            self.as_mut().rust_mut().day = value;
            self.as_mut().day_changed();
            self.show_day();
        }
    }

    pub fn refresh(mut self: Pin<&mut Self>) {
        let camera = self.camera.to_string();
        if camera.is_empty() {
            return;
        }
        self.as_mut().rust_mut().latest_request += 1;
        let request = self.latest_request;
        self.as_mut().set_loading(true);
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let zone = frigate::encode(&recorded::time_zone_name_or_utc());
            let days = get(&format!("/api/recordings/summary?timezone={zone}"));
            let summary = get(&format!(
                "/api/{}/recordings/summary?timezone={zone}",
                frigate::encode(&camera)
            ));
            let _ = qt_thread.queue(move |this| {
                if this.latest_request == request {
                    this.take(days, summary);
                }
            });
        });
    }

    fn take(mut self: Pin<&mut Self>, days: Result<Value, String>, summary: Result<Value, String>) {
        self.as_mut().set_loading(false);
        let error = days.as_ref().err().or(summary.as_ref().err());
        let error = error.map_or_else(QString::default, QString::from);
        self.as_mut().set_error(error);
        let (rows, some, all) = recorded::days(&days.unwrap_or_default());
        let latest = rows.first().and_then(|r| r["day"].as_str()).unwrap_or("");
        let latest = QString::from(latest);
        self.as_mut().set_days(to_variant(&Value::Array(rows)));
        self.as_mut().set_recorded(count(some));
        self.as_mut().set_all(count(all));
        self.as_mut().rust_mut().summary_of_every_day = summary.unwrap_or_default();
        if self.day.is_empty() {
            self.set_day(latest);
        } else {
            self.show_day();
        }
    }

    fn show_day(mut self: Pin<&mut Self>) {
        let (rows, whole) = recorded::hours(&self.summary_of_every_day, &self.day.to_string());
        self.as_mut().set_hours(to_variant(&Value::Array(rows)));
        self.as_mut().set_seconds(whole.recorded_seconds);
        self.as_mut().set_events(whole.events);
        self.as_mut().set_objects(whole.objects);
        self.set_motion(whole.motion);
    }
}
