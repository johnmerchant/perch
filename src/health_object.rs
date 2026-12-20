//! `FrigateHealth`: watches Frigate's server while Perch runs. It reads
//! `/api/stats` every 15 seconds (as often as Frigate refreshes them) and
//! `/api/recordings/storage` every few minutes, keeps a few hours of
//! history for the System page's charts, and raises `notice` for health
//! notifications (see `health::Monitor`). The figures and rules are in
//! `health`; this runs them and hands QML the results.

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module, so the crate's
// `unsafe_code = "deny"` is lifted for this file only. The generated code
// also boxes the Rust struct and compares the f64 properties for changes.
#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    clippy::float_cmp
)]

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("cxx-qt-lib/qcolor.h");
        type QColor = cxx_qt_lib::QColor;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// Frigate's `/api/config`, as JSON (`FrigateClient.configJson`):
        /// camera names, and which are turned off.
        #[qproperty(QString, config_json, READ, WRITE = set_config_json, NOTIFY, cxx_name = "configJson")]
        /// The event socket's camera state (`FrigateClient.cameraState`),
        /// for cameras turned off since.
        #[qproperty(QVariant, camera_state, READ, WRITE = set_camera_state, NOTIFY, cxx_name = "cameraState")]
        /// Stats Frigate pushed on the event socket (`FrigateClient.stats`):
        /// taken as they come when newer than the last read.
        #[qproperty(QVariant, pushed_stats, READ, WRITE = set_pushed_stats, NOTIFY, cxx_name = "pushedStats")]
        /// Say when a camera is offline for a minute, and back.
        #[qproperty(bool, notify_offline, cxx_name = "notifyOffline")]
        /// Say when free space for recordings falls below this (GB); 0 for
        /// never.
        #[qproperty(i32, low_storage_gb, cxx_name = "lowStorageGb")]
        /// Notifications are paused: track, but say nothing.
        #[qproperty(bool, paused)]
        /// The latest `/api/stats`, as Frigate sent it.
        #[qproperty(QVariant, stats)]
        /// The overview: system load, detectors, GPUs, disks, cameras
        /// online (see `health::overview`); -1 for figures Frigate lacks.
        #[qproperty(QVariant, overview)]
        /// Each camera's health (see `health::camera_rows`).
        #[qproperty(QVariant, cameras)]
        /// Recordings by camera, and totals (see `health::storage`).
        #[qproperty(QVariant, storage)]
        /// `/api/recordings/storage` answered (it is for admins only).
        #[qproperty(bool, storage_known, cxx_name = "storageKnown")]
        /// The charts' series: {cpu, detector, gpu: [...], minutes}.
        #[qproperty(QVariant, history)]
        /// The latest notice: "offline", "online" or "storage".
        #[qproperty(QString, notice_kind, cxx_name = "noticeKind")]
        /// ... the camera it is about, by name as shown ...
        #[qproperty(QString, notice_camera, cxx_name = "noticeCamera")]
        /// ... and for "storage", the free space (MiB).
        #[qproperty(f64, notice_free, cxx_name = "noticeFree")]
        type FrigateHealth = super::FrigateHealthRust;

        #[cxx_name = "setConfigJson"]
        fn set_config_json(self: Pin<&mut Self>, value: QString);

        #[cxx_name = "setCameraState"]
        fn set_camera_state(self: Pin<&mut Self>, value: QVariant);

        #[cxx_name = "setPushedStats"]
        fn set_pushed_stats(self: Pin<&mut Self>, value: QVariant);

        /// Read the stats and storage again now.
        #[qinvokable]
        fn refresh(self: Pin<&mut Self>);

        /// A line chart of `values` (a series from `history`) for an
        /// `Image`, `width` by `height`, in `color`; from 0 to `max`, or to
        /// the values' own top when 0. Empty until there are two points.
        #[qinvokable]
        fn chart(
            &self,
            values: &QVariant,
            max: f64,
            width: f64,
            height: f64,
            color: &QColor,
        ) -> QUrl;

        /// Something to tell the user: see `noticeKind`.
        #[qsignal]
        fn notice(self: Pin<&mut Self>);
    }

    impl cxx_qt::Threading for FrigateHealth {}
    impl cxx_qt::Initialize for FrigateHealth {}
}

use crate::health::{self, Cameras, History, Monitor, Notice};
use crate::session;
use crate::variant::{from_variant, to_variant};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QColor, QString, QUrl, QVariant};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How often to read the stats when Frigate does not say when it took
/// them: it refreshes them this often.
const STATS_EVERY: Duration = Duration::from_secs(15);
/// Read recordings by camera every this many stats.
const STORAGE_EVERY: u32 = 20;

#[derive(Default)]
pub struct FrigateHealthRust {
    config_json: QString,
    camera_state: QVariant,
    pushed_stats: QVariant,
    notify_offline: bool,
    low_storage_gb: i32,
    paused: bool,
    stats: QVariant,
    overview: QVariant,
    cameras: QVariant,
    storage: QVariant,
    storage_known: bool,
    history: QVariant,
    notice_kind: QString,
    notice_camera: QString,
    notice_free: f64,
    latest: Value,
    storage_answer: Value,
    known: Cameras,
    config: Value,
    series: History,
    monitor: Monitor,
    /// Asks the reading thread to read now.
    wake: Arc<AtomicBool>,
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// GET a path on the current session: its JSON, if it answered with some.
fn fetch(path: &str) -> Option<Value> {
    let (status, body) = crate::client_object::http("GET", path, None);
    if !crate::client_object::success(status) {
        return None;
    }
    serde_json::from_str(&body).ok()
}

/// What the reading thread hands the Qt thread.
enum Reading {
    /// A new session: forget the last one's history.
    Session,
    History(Value),
    Stats(Value),
    Storage(Option<Value>),
}

impl cxx_qt::Initialize for qobject::FrigateHealth {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().publish();
        let wake = self.rust().wake.clone();
        let qt_thread = self.qt_thread();
        let spawned = std::thread::Builder::new()
            .name("frigate-health".into())
            .spawn(move || {
                let mut session_seen: Option<Arc<session::Session>> = None;
                let mut tick: u32 = 0;
                loop {
                    let connected = session::current();
                    // Until connected, look again soon.
                    let mut every = if connected.is_some() {
                        STATS_EVERY
                    } else {
                        Duration::from_secs(1)
                    };
                    if let Some(s) = connected {
                        let mut readings = Vec::new();
                        let fresh = !session_seen.as_ref().is_some_and(|o| Arc::ptr_eq(o, &s));
                        if fresh {
                            session_seen = Some(s);
                            tick = 0;
                            readings.push(Reading::Session);
                            // What Frigate kept (its last 20 minutes), for
                            // the charts. Admins only; fine without.
                            let keys = "service.last_updated,cpu_usages.cpu,cpu_usages.mem,\
                                        detectors.inference_speed,gpu_usages.gpu,npu_usages.npu";
                            if let Some(h) = fetch(&format!("/api/stats/history?keys={keys}")) {
                                readings.push(Reading::History(h));
                            }
                        }
                        if let Some(stats) = fetch("/api/stats") {
                            // Next, just after Frigate's next snapshot.
                            every = health::next_read(health::taken(&stats), now());
                            readings.push(Reading::Stats(stats));
                        }
                        if tick.is_multiple_of(STORAGE_EVERY) {
                            readings.push(Reading::Storage(fetch("/api/recordings/storage")));
                        }
                        tick = tick.wrapping_add(1);
                        for r in readings {
                            if qt_thread.queue(move |this| this.take(r)).is_err() {
                                return; // the object is gone
                            }
                        }
                    } else {
                        session_seen = None;
                    }
                    // Sleep, waking early when asked to read now.
                    let mut waited = Duration::ZERO;
                    while waited < every && !wake.swap(false, Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(250));
                        waited += Duration::from_millis(250);
                    }
                    if waited < every {
                        tick = 0; // a refresh reads storage too
                    }
                }
            });
        if let Err(e) = spawned {
            log::error!("no server health: could not start its thread: {e}");
        }
    }
}

impl qobject::FrigateHealth {
    pub fn set_config_json(mut self: Pin<&mut Self>, value: QString) {
        if value == self.rust().config_json {
            return;
        }
        let config = serde_json::from_str(&value.to_string()).unwrap_or(Value::Null);
        self.as_mut().rust_mut().config_json = value;
        self.as_mut().rust_mut().config = config;
        self.as_mut().config_json_changed();
        self.cameras_changed_by_user();
    }

    pub fn set_camera_state(mut self: Pin<&mut Self>, value: QVariant) {
        self.as_mut().rust_mut().camera_state = value;
        self.as_mut().camera_state_changed();
        self.cameras_changed_by_user();
    }

    pub fn set_pushed_stats(mut self: Pin<&mut Self>, value: QVariant) {
        let stats = from_variant(&value);
        self.as_mut().rust_mut().pushed_stats = value;
        self.as_mut().pushed_stats_changed();
        if stats.as_object().is_some_and(|o| !o.is_empty()) {
            self.take(Reading::Stats(stats));
        }
    }

    fn cameras_changed_by_user(mut self: Pin<&mut Self>) {
        let state = from_variant(&self.rust().camera_state);
        let known = Cameras::new(&self.rust().config, &state);
        // The state changes with every motion and object count; only names
        // and cameras turned on or off matter here.
        if known == self.rust().known {
            return;
        }
        self.as_mut().rust_mut().known = known;
        self.publish();
    }

    pub fn refresh(self: Pin<&mut Self>) {
        self.rust().wake.store(true, Ordering::Relaxed);
    }

    pub fn chart(
        &self,
        values: &QVariant,
        max: f64,
        width: f64,
        height: f64,
        color: &QColor,
    ) -> QUrl {
        let color = format!(
            "#{:02x}{:02x}{:02x}",
            color.red().clamp(0, 255),
            color.green().clamp(0, 255),
            color.blue().clamp(0, 255)
        );
        let series = health::series(&from_variant(values));
        QUrl::from(&QString::from(
            health::chart_url(&series, max, width, height, &color).as_str(),
        ))
    }

    fn take(mut self: Pin<&mut Self>, reading: Reading) {
        match reading {
            Reading::Session => {
                let mut r = self.as_mut().rust_mut();
                r.series.clear();
                r.monitor.reset();
                r.latest = Value::Null;
                r.storage_answer = Value::Null;
            }
            Reading::History(list) => {
                for s in list.as_array().into_iter().flatten() {
                    if let Some(s) = health::sample(s) {
                        self.as_mut().rust_mut().series.push(s);
                    }
                }
            }
            Reading::Stats(stats) => {
                // The same snapshot again (read, then pushed): nothing new.
                if !health::is_newer(&stats, &self.rust().latest) {
                    return;
                }
                if let Some(s) = health::sample(&stats) {
                    self.as_mut().rust_mut().series.push(s);
                }
                self.as_mut().rust_mut().latest = stats;
                self.as_mut().check();
            }
            Reading::Storage(answer) => {
                self.as_mut().set_storage_known(answer.is_some());
                self.as_mut().rust_mut().storage_answer = answer.unwrap_or(Value::Null);
            }
        }
        self.publish();
    }

    /// Notices for the latest stats.
    fn check(mut self: Pin<&mut Self>) {
        let stats = &self.rust().latest;
        let cameras = health::offline_cameras(stats, &self.rust().known);
        let free = health::recordings_space(stats).map(|s| s.0);
        let announce = *self.notify_offline() && !*self.paused();
        let paused = *self.paused();
        let threshold = f64::from(*self.low_storage_gb()) * 1024.0;
        let mut notices = self
            .as_mut()
            .rust_mut()
            .monitor
            .cameras(now(), &cameras, announce);
        // While paused, low storage waits to be said until notifications
        // resume.
        if !paused {
            notices.extend(self.as_mut().rust_mut().monitor.storage(free, threshold));
        }
        for n in notices {
            let (kind, camera, free) = match n {
                Notice::Offline(c) => ("offline", self.rust().known.name(&c), 0.0),
                Notice::Online(c) => ("online", self.rust().known.name(&c), 0.0),
                Notice::StorageLow(free) => ("storage", String::new(), free),
            };
            self.as_mut().set_notice_kind(QString::from(kind));
            self.as_mut()
                .set_notice_camera(QString::from(camera.as_str()));
            self.as_mut().set_notice_free(free);
            self.as_mut().notice();
        }
    }

    /// Hand QML what it shows.
    fn publish(mut self: Pin<&mut Self>) {
        let r = self.rust();
        let rows = health::camera_rows(&r.latest, &r.known, &r.monitor.offline_since, now());
        let overview = health::overview(&r.latest, &rows);
        let storage = health::storage(&r.storage_answer, &r.latest, &r.known);
        let history = r.series.to_value();
        let stats = if r.latest.is_null() {
            serde_json::json!({})
        } else {
            r.latest.clone()
        };
        self.as_mut().set_stats(to_variant(&stats));
        self.as_mut().set_cameras(to_variant(&Value::Array(rows)));
        self.as_mut().set_overview(to_variant(&overview));
        self.as_mut().set_storage(to_variant(&storage));
        self.as_mut().set_history(to_variant(&history));
    }
}
