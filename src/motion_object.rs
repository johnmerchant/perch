#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    clippy::float_cmp,
    reason = "cxx-qt's bridge generates unsafe FFI glue and takes no attribute itself, boxes the Rust struct and compares f64 properties"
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
        #[qproperty(QString, version, READ, WRITE = set_version, NOTIFY)]
        #[qproperty(bool, available)]
        #[qproperty(QString, camera)]
        #[qproperty(i32, threshold)]
        #[qproperty(f64, min_area, cxx_name = "minArea")]
        #[qproperty(i32, max_results, cxx_name = "maxResults")]
        #[qproperty(f64, region_x, cxx_name = "regionX")]
        #[qproperty(f64, region_y, cxx_name = "regionY")]
        #[qproperty(f64, region_w, cxx_name = "regionW")]
        #[qproperty(f64, region_h, cxx_name = "regionH")]
        #[qproperty(bool, has_region, cxx_name = "hasRegion")]
        #[qproperty(bool, running)]
        #[qproperty(f64, progress)]
        #[qproperty(f64, scanning)]
        #[qproperty(bool, searched)]
        #[qproperty(QVariant, results)]
        #[qproperty(i32, count)]
        #[qproperty(QString, error)]
        type MotionSearch = super::MotionSearchRust;

        #[cxx_name = "setVersion"]
        fn set_version(self: Pin<&mut Self>, version: QString);

        #[qinvokable]
        #[cxx_name = "beginRegion"]
        fn begin_region(self: Pin<&mut Self>, x: f64, y: f64);
        #[qinvokable]
        #[cxx_name = "dragRegion"]
        fn drag_region(self: Pin<&mut Self>, x: f64, y: f64);
        #[qinvokable]
        #[cxx_name = "setRegion"]
        fn set_region(self: Pin<&mut Self>, x: f64, y: f64, w: f64, h: f64);
        #[qinvokable]
        #[cxx_name = "clearRegion"]
        fn clear_region(self: Pin<&mut Self>);

        #[qinvokable]
        fn start(self: Pin<&mut Self>, start: f64, end: f64);
        #[qinvokable]
        fn cancel(self: Pin<&mut Self>);

        #[qinvokable]
        #[cxx_name = "periodStart"]
        fn period_start(&self, day: &QString, from: &QString, to: &QString) -> f64;
        #[qinvokable]
        #[cxx_name = "periodEnd"]
        fn period_end(&self, day: &QString, from: &QString, to: &QString) -> f64;

        #[qsignal]
        fn failed(self: Pin<&mut Self>);
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, json, READ, WRITE = set_json, NOTIFY)]
        #[qproperty(QString, camera, READ, WRITE = set_camera, NOTIFY)]
        #[qproperty(QVariant, rows)]
        #[qproperty(i32, count)]
        type MotionPresets = super::MotionPresetsRust;

        #[cxx_name = "setJson"]
        fn set_json(self: Pin<&mut Self>, json: QString);
        #[cxx_name = "setCamera"]
        fn set_camera(self: Pin<&mut Self>, camera: QString);

        #[qinvokable]
        #[cxx_name = "withPreset"]
        fn with_preset(
            &self,
            name: &QString,
            camera: &QString,
            x: f64,
            y: f64,
            w: f64,
            h: f64,
        ) -> QString;
        #[qinvokable]
        #[cxx_name = "withoutPreset"]
        fn without_preset(&self, key: i32) -> QString;
    }

    impl cxx_qt::Threading for MotionSearch {}
    impl cxx_qt::Threading for MotionPresets {}
}

use crate::cases::version_at_least;
use crate::client_object::{http_json, success};
use crate::motion::{self, Region, Settings, Status};
use crate::variant::to_variant;
use crate::{frigate, period};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QVariant};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub struct MotionSearchRust {
    version: QString,
    available: bool,
    camera: QString,
    threshold: i32,
    min_area: f64,
    max_results: i32,
    region_x: f64,
    region_y: f64,
    region_w: f64,
    region_h: f64,
    has_region: bool,
    running: bool,
    progress: f64,
    scanning: f64,
    searched: bool,
    results: QVariant,
    count: i32,
    error: QString,
    drag_start: (f64, f64),
    stop: Option<Arc<AtomicBool>>,
}

const FRIGATE_WEB_UI_THRESHOLD: i32 = 30;
const FRIGATE_WEB_UI_MIN_AREA_PERCENT: f64 = 20.0;

impl Default for MotionSearchRust {
    fn default() -> Self {
        Self {
            version: QString::default(),
            available: false,
            camera: QString::default(),
            threshold: FRIGATE_WEB_UI_THRESHOLD,
            min_area: FRIGATE_WEB_UI_MIN_AREA_PERCENT,
            max_results: 50,
            region_x: 0.0,
            region_y: 0.0,
            region_w: 0.0,
            region_h: 0.0,
            has_region: false,
            running: false,
            progress: 0.0,
            scanning: 0.0,
            searched: false,
            results: QVariant::default(),
            count: 0,
            error: QString::default(),
            drag_start: (0.0, 0.0),
            stop: None,
        }
    }
}

impl Drop for MotionSearchRust {
    fn drop(&mut self) {
        self.tell_thread_to_cancel_the_job();
    }
}

impl MotionSearchRust {
    fn tell_thread_to_cancel_the_job(&self) {
        if let Some(stop) = &self.stop {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

type SearchUpdate = Box<dyn FnOnce(Pin<&mut qobject::MotionSearch>) + Send>;

const POLL_INTERVAL: Duration = Duration::from_millis(1000);

impl qobject::MotionSearch {
    pub fn set_version(mut self: Pin<&mut Self>, version: QString) {
        if self.version == version {
            return;
        }
        let available = version_at_least(&version.to_string(), 0, 18);
        self.as_mut().rust_mut().version = version;
        self.as_mut().version_changed();
        self.as_mut().set_available(available);
    }

    fn show_region(mut self: Pin<&mut Self>, r: Region) {
        self.as_mut().set_region_x(r.x);
        self.as_mut().set_region_y(r.y);
        self.as_mut().set_region_w(r.w);
        self.as_mut().set_region_h(r.h);
        self.as_mut().set_has_region(r.is_usable());
    }

    fn region(&self) -> Region {
        Region {
            x: self.region_x,
            y: self.region_y,
            w: self.region_w,
            h: self.region_h,
        }
    }

    pub fn begin_region(mut self: Pin<&mut Self>, x: f64, y: f64) {
        self.as_mut().rust_mut().drag_start = (x, y);
        self.show_region(Region::between(x, y, x, y));
    }

    pub fn drag_region(self: Pin<&mut Self>, x: f64, y: f64) {
        let (ax, ay) = self.drag_start;
        self.show_region(Region::between(ax, ay, x, y));
    }

    pub fn set_region(self: Pin<&mut Self>, x: f64, y: f64, w: f64, h: f64) {
        self.show_region(Region { x, y, w, h }.clamped());
    }

    pub fn clear_region(self: Pin<&mut Self>) {
        self.show_region(Region::default());
    }

    pub fn period_start(&self, day: &QString, from: &QString, to: &QString) -> f64 {
        period::local_period(&day.to_string(), &from.to_string(), &to.to_string()).0
    }

    pub fn period_end(&self, day: &QString, from: &QString, to: &QString) -> f64 {
        period::local_period(&day.to_string(), &from.to_string(), &to.to_string()).1
    }

    fn fail(mut self: Pin<&mut Self>, message: &str) {
        self.as_mut().set_running(false);
        self.as_mut().set_error(QString::from(message));
        self.as_mut().failed();
    }

    fn show_results(mut self: Pin<&mut Self>, rows: Vec<Value>) {
        self.as_mut()
            .set_count(i32::try_from(rows.len()).unwrap_or(i32::MAX));
        self.as_mut().set_results(to_variant(&Value::Array(rows)));
    }

    pub fn cancel(mut self: Pin<&mut Self>) {
        if let Some(stop) = self.as_mut().rust_mut().stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
        self.as_mut().set_running(false);
    }

    pub fn start(mut self: Pin<&mut Self>, start: f64, end: f64) {
        self.as_mut().cancel();
        let camera = self.camera.to_string();
        let region = self.region();
        if camera.is_empty() || !region.is_usable() {
            return self.fail("Draw the region to search on the picture first.");
        }
        if !start.is_finite() || !end.is_finite() || end <= start {
            return self.fail("The search's end must come after its start.");
        }
        let settings = Settings {
            pixel_threshold: self.threshold,
            min_area_percent: self.min_area,
            max_results: self.max_results,
        };
        let body = motion::request_body(start, end, &region, &settings);
        let stop = Arc::new(AtomicBool::new(false));
        self.as_mut().rust_mut().stop = Some(stop.clone());
        self.as_mut().set_error(QString::default());
        self.as_mut().set_searched(true);
        self.as_mut().set_progress(0.0);
        self.as_mut().set_scanning(start);
        self.as_mut().show_results(Vec::new());
        self.as_mut().set_running(true);
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let base = format!("/api/{}/search/motion", frigate::encode(&camera));
            let this_search = stop.clone();
            let update_unless_superseded = move |f: SearchUpdate| {
                let this_search = this_search.clone();
                let _ = qt_thread.queue(move |this| {
                    if this
                        .stop
                        .as_ref()
                        .is_some_and(|s| Arc::ptr_eq(s, &this_search))
                    {
                        f(this);
                    }
                });
            };
            let (status, text) = http_json("POST", &base, &body);
            let job = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v["job_id"].as_str().map(str::to_owned))
                .filter(|_| success(status));
            let Some(job) = job else {
                let message = match frigate::error_message(&text) {
                    m if !m.is_empty() && m.len() < 300 => m,
                    _ => format!("Frigate answered HTTP {status}."),
                };
                return update_unless_superseded(Box::new(move |this| {
                    this.fail(&format!("Could not start the search: {message}"));
                }));
            };
            let status_path = format!("{base}/{}", frigate::encode(&job));
            loop {
                std::thread::sleep(POLL_INTERVAL);
                if stop.load(Ordering::Relaxed) {
                    let _ = http_json("POST", &format!("{status_path}/cancel"), &Value::Null);
                    return;
                }
                let (code, text) = http_json("GET", &status_path, &Value::Null);
                if !success(code) {
                    let message = match frigate::error_message(&text) {
                        m if !m.is_empty() && m.len() < 300 => m,
                        _ => format!("Frigate answered HTTP {code}."),
                    };
                    return update_unless_superseded(Box::new(move |this| {
                        this.fail(&format!("The search stopped: {message}"));
                    }));
                }
                let s: Status = serde_json::from_str::<Value>(&text)
                    .map(|v| crate::model::from_value(&v))
                    .unwrap_or_default();
                let finished = s.finished();
                let camera = camera.clone();
                update_unless_superseded(Box::new(move |mut this| {
                    if let Some(hits) = &s.results {
                        this.as_mut().show_results(motion::rows(&camera, hits));
                    }
                    if let Some(p) = s.progress {
                        this.as_mut().set_progress(p.clamp(0.0, 1.0));
                    }
                    if let Some(t) = s.scanning_timestamp {
                        this.as_mut().set_scanning(t);
                    }
                    if finished {
                        this.as_mut().rust_mut().stop = None;
                        match s.failure() {
                            m if m.is_empty() => this.as_mut().set_running(false),
                            m => this.fail(&m),
                        }
                    }
                }));
                if finished {
                    return;
                }
            }
        });
    }
}

#[derive(Default)]
pub struct MotionPresetsRust {
    json: QString,
    camera: QString,
    rows: QVariant,
    count: i32,
}

impl qobject::MotionPresets {
    pub fn set_json(mut self: Pin<&mut Self>, json: QString) {
        if self.json != json {
            self.as_mut().rust_mut().json = json;
            self.as_mut().json_changed();
            self.show();
        }
    }

    pub fn set_camera(mut self: Pin<&mut Self>, camera: QString) {
        if self.camera != camera {
            self.as_mut().rust_mut().camera = camera;
            self.as_mut().camera_changed();
            self.show();
        }
    }

    fn show(mut self: Pin<&mut Self>) {
        let rows = motion::preset_rows(&self.json.to_string(), &self.camera.to_string());
        self.as_mut()
            .set_count(i32::try_from(rows.len()).unwrap_or(i32::MAX));
        self.as_mut().set_rows(to_variant(&Value::Array(rows)));
    }

    pub fn with_preset(
        &self,
        name: &QString,
        camera: &QString,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    ) -> QString {
        let preset = motion::Preset {
            name: name.to_string(),
            camera: camera.to_string(),
            region: Region { x, y, w, h },
        };
        QString::from(motion::with_preset(&self.json.to_string(), preset).as_str())
    }

    pub fn without_preset(&self, key: i32) -> QString {
        QString::from(motion::without_preset(&self.json.to_string(), key).as_str())
    }
}
