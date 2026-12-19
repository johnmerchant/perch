//! `MotionSearch`: one camera's motion search. QML draws the region with
//! `beginRegion` and `dragRegion` (in fractions of the picture), then
//! `start`s a search over a period; Frigate runs it as a job, which this
//! polls, showing the moments found as they come. `MotionPresets`: the
//! regions saved in settings. The logic is in `motion`.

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
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// Frigate's version (`FrigateClient.version`): this needs 0.18.
        #[qproperty(QString, version, READ, WRITE = set_version, NOTIFY)]
        /// Frigate can search for motion.
        #[qproperty(bool, available)]
        /// The camera to search.
        #[qproperty(QString, camera)]
        /// How much a pixel must change to count (1-255; Frigate's default
        /// is 30), and how much of the region (percent).
        #[qproperty(i32, threshold)]
        #[qproperty(f64, min_area, cxx_name = "minArea")]
        /// At most this many moments (1-200).
        #[qproperty(i32, max_results, cxx_name = "maxResults")]
        /// The region, in fractions of the picture.
        #[qproperty(f64, region_x, cxx_name = "regionX")]
        #[qproperty(f64, region_y, cxx_name = "regionY")]
        #[qproperty(f64, region_w, cxx_name = "regionW")]
        #[qproperty(f64, region_h, cxx_name = "regionH")]
        /// The region is big enough to search.
        #[qproperty(bool, has_region, cxx_name = "hasRegion")]
        /// A search is on its way.
        #[qproperty(bool, running)]
        /// How far it has got (0 to 1), and the time it is looking at.
        #[qproperty(f64, progress)]
        #[qproperty(f64, scanning)]
        /// A search has been started since the page opened.
        #[qproperty(bool, searched)]
        /// The moments found: {time, change (percent of the region),
        /// thumb (the recording's picture then, a path on Frigate)}.
        #[qproperty(QVariant, results)]
        #[qproperty(i32, count)]
        /// Why the last search failed, for showing.
        #[qproperty(QString, error)]
        type MotionSearch = super::MotionSearchRust;

        #[cxx_name = "setVersion"]
        fn set_version(self: Pin<&mut Self>, version: QString);

        /// Start drawing the region at a point of the picture.
        #[qinvokable]
        #[cxx_name = "beginRegion"]
        fn begin_region(self: Pin<&mut Self>, x: f64, y: f64);
        /// Drag its other corner to a point.
        #[qinvokable]
        #[cxx_name = "dragRegion"]
        fn drag_region(self: Pin<&mut Self>, x: f64, y: f64);
        /// Set the whole region (from a preset).
        #[qinvokable]
        #[cxx_name = "setRegion"]
        fn set_region(self: Pin<&mut Self>, x: f64, y: f64, w: f64, h: f64);
        #[qinvokable]
        #[cxx_name = "clearRegion"]
        fn clear_region(self: Pin<&mut Self>);

        /// Search the region between two times (Unix seconds), stopping any
        /// search before.
        #[qinvokable]
        fn start(self: Pin<&mut Self>, start: f64, end: f64);
        /// Stop the search; what it found stays.
        #[qinvokable]
        fn cancel(self: Pin<&mut Self>);

        /// The start, in Unix seconds, of a period typed as a day
        /// ("2026-12-20") and two times ("21:00"); NaN if it isn't one.
        #[qinvokable]
        #[cxx_name = "periodStart"]
        fn period_start(&self, day: &QString, from: &QString, to: &QString) -> f64;
        /// ... and its end, on the next day when not after the start.
        #[qinvokable]
        #[cxx_name = "periodEnd"]
        fn period_end(&self, day: &QString, from: &QString, to: &QString) -> f64;

        /// The search failed: `error` says why.
        #[qsignal]
        fn failed(self: Pin<&mut Self>);
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// The setting that holds them (`AppSettings.motionPresets`).
        #[qproperty(QString, json, READ, WRITE = set_json, NOTIFY)]
        /// Only this camera's, or every camera's when empty.
        #[qproperty(QString, camera, READ, WRITE = set_camera, NOTIFY)]
        /// {key, name, camera, rx, ry, rw, rh}; `key` names it to `withoutPreset`.
        #[qproperty(QVariant, rows)]
        #[qproperty(i32, count)]
        type MotionPresets = super::MotionPresetsRust;

        #[cxx_name = "setJson"]
        fn set_json(self: Pin<&mut Self>, json: QString);
        #[cxx_name = "setCamera"]
        fn set_camera(self: Pin<&mut Self>, camera: QString);

        /// The setting with a region saved under `name` for `camera`
        /// (replacing one of that name).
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
        /// The setting without the preset `key`.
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
    /// Where the region's drag began.
    anchor: (f64, f64),
    /// Set to stop the running search.
    stop: Option<Arc<AtomicBool>>,
}

impl Default for MotionSearchRust {
    fn default() -> Self {
        Self {
            version: QString::default(),
            available: false,
            camera: QString::default(),
            // Frigate's web UI starts here.
            threshold: 30,
            min_area: 20.0,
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
            anchor: (0.0, 0.0),
            stop: None,
        }
    }
}

impl Drop for MotionSearchRust {
    fn drop(&mut self) {
        // The page closed: its search's thread cancels the job.
        if let Some(stop) = &self.stop {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

/// A change to the search's object, from its thread.
type Update = Box<dyn FnOnce(Pin<&mut qobject::MotionSearch>) + Send>;

/// How often to ask how the search is going.
const POLL: Duration = Duration::from_millis(1000);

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
        self.as_mut().rust_mut().anchor = (x, y);
        self.show_region(Region::between(x, y, x, y));
    }

    pub fn drag_region(self: Pin<&mut Self>, x: f64, y: f64) {
        let (ax, ay) = self.anchor;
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
            threshold: self.threshold,
            min_area: self.min_area,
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
            // Updates for this search only: a newer one replaces `stop`.
            let current = stop.clone();
            let update = move |f: Update| {
                let current = current.clone();
                let _ = qt_thread.queue(move |this| {
                    if this.stop.as_ref().is_some_and(|s| Arc::ptr_eq(s, &current)) {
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
                return update(Box::new(move |this| {
                    this.fail(&format!("Could not start the search: {message}"));
                }));
            };
            let status_path = format!("{base}/{}", frigate::encode(&job));
            loop {
                std::thread::sleep(POLL);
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
                    return update(Box::new(move |this| {
                        this.fail(&format!("The search stopped: {message}"));
                    }));
                }
                let s: Status = serde_json::from_str::<Value>(&text)
                    .map(|v| crate::model::from_value(&v))
                    .unwrap_or_default();
                let finished = s.finished();
                let camera = camera.clone();
                update(Box::new(move |mut this| {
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
