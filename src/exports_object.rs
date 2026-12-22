//! `ExportLibrary`: Frigate's exports and the cases that group them, for the
//! Exports page and the export dialog: rows by case, case and export
//! changes, saving a whole case to a folder, and starting an export.
//! `RecordingCoverage`: how much of a period a camera has recordings for.
//! The logic is in `cases`.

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
        /// Frigate's version (`FrigateClient.version`): cases need 0.18.
        #[qproperty(QString, version, READ, WRITE = set_version, NOTIFY)]
        /// Frigate has export cases.
        #[qproperty(bool, cases_available, cxx_name = "casesAvailable")]
        /// Which exports `rows` holds: "" for all, "unassigned" for those in
        /// no case, or a case's id.
        #[qproperty(QString, filter, READ, WRITE = set_filter, NOTIFY)]
        /// What to call all exports, and those in no case, in `filters`.
        #[qproperty(QString, all_text, cxx_name = "allText")]
        #[qproperty(QString, unfiled_text, cxx_name = "unfiledText")]
        /// The exports shown, newest first: {exportId, name, camera, date,
        /// inProgress, video, thumb (paths on Frigate), caseId, caseName}.
        #[qproperty(QVariant, rows)]
        /// The filters: {key, label, name, count}, all and unfiled first.
        #[qproperty(QVariant, filters)]
        /// Where an export can go: {key, label}, no case ("") first.
        #[qproperty(QVariant, choices)]
        /// Where `filter` is in `filters`.
        #[qproperty(i32, filter_index, cxx_name = "filterIndex")]
        /// The case `filter` names, or "" when it names none.
        #[qproperty(QString, case_name, cxx_name = "caseName")]
        /// The number of rows.
        #[qproperty(i32, count)]
        #[qproperty(bool, loading)]
        /// Some export is still being made.
        #[qproperty(bool, any_in_progress, cxx_name = "anyInProgress")]
        /// A case is being saved to a folder: how far along.
        #[qproperty(bool, downloading)]
        #[qproperty(i32, download_done, cxx_name = "downloadDone")]
        #[qproperty(i32, download_total, cxx_name = "downloadTotal")]
        /// Where the last case was saved (a file:// URL).
        #[qproperty(QString, folder)]
        /// Why the last action failed, for showing.
        #[qproperty(QString, error)]
        type ExportLibrary = super::ExportLibraryRust;

        #[cxx_name = "setVersion"]
        fn set_version(self: Pin<&mut Self>, version: QString);
        #[cxx_name = "setFilter"]
        fn set_filter(self: Pin<&mut Self>, filter: QString);

        /// Fetch the exports, and the cases when Frigate has them.
        #[qinvokable]
        fn reload(self: Pin<&mut Self>);

        #[qinvokable]
        #[cxx_name = "createCase"]
        fn create_case(self: Pin<&mut Self>, name: &QString);
        #[qinvokable]
        #[cxx_name = "renameCase"]
        fn rename_case(self: Pin<&mut Self>, id: &QString, name: &QString);
        /// Delete a case; its exports stay, unfiled, unless `with_exports`.
        #[qinvokable]
        #[cxx_name = "deleteCase"]
        fn delete_case(self: Pin<&mut Self>, id: &QString, with_exports: bool);
        /// Put an export in a case, or in none ("").
        #[qinvokable]
        #[cxx_name = "fileExport"]
        fn file_export(self: Pin<&mut Self>, export_id: &QString, case_id: &QString);
        #[qinvokable]
        #[cxx_name = "renameExport"]
        fn rename_export(self: Pin<&mut Self>, export_id: &QString, name: &QString);
        #[qinvokable]
        #[cxx_name = "deleteExport"]
        fn delete_export(self: Pin<&mut Self>, export_id: &QString);
        /// Save every finished export of a case to `folder` (a file:// URL
        /// or a path), one MP4 each, named after the export.
        #[qinvokable]
        #[cxx_name = "downloadCase"]
        fn download_case(self: Pin<&mut Self>, case_id: &QString, folder: &QString);
        /// Ask Frigate to export a camera's recordings, into a case ("" for
        /// none).
        #[qinvokable]
        #[cxx_name = "startExport"]
        fn start_export(
            self: Pin<&mut Self>,
            camera: &QString,
            start: f64,
            end: f64,
            name: &QString,
            case_id: &QString,
        );

        /// An action failed: `error` says why.
        #[qsignal]
        fn failed(self: Pin<&mut Self>);
        /// An export was started.
        #[qsignal]
        fn exported(self: Pin<&mut Self>);
        /// A case was saved to `folder`.
        #[qsignal]
        fn downloaded(self: Pin<&mut Self>);
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// The camera and period to look at (Unix seconds); checked again
        /// whenever one changes.
        #[qproperty(QString, camera, READ, WRITE = set_camera, NOTIFY)]
        #[qproperty(f64, start, READ, WRITE = set_start, NOTIFY)]
        #[qproperty(f64, end, READ, WRITE = set_end, NOTIFY)]
        /// "" (nothing to check), "checking", "full", "partial", "none",
        /// or "unknown" (Frigate did not say).
        #[qproperty(QString, state)]
        /// Seconds of the period with recordings, and its length.
        #[qproperty(f64, covered)]
        #[qproperty(f64, length)]
        /// Stretches of it without recordings.
        #[qproperty(i32, gaps)]
        type RecordingCoverage = super::RecordingCoverageRust;

        #[cxx_name = "setCamera"]
        fn set_camera(self: Pin<&mut Self>, camera: QString);
        #[cxx_name = "setStart"]
        fn set_start(self: Pin<&mut Self>, start: f64);
        #[cxx_name = "setEnd"]
        fn set_end(self: Pin<&mut Self>, end: f64);

        /// The start, in Unix seconds, of a period typed as a day
        /// ("2026-12-20") and two times ("21:00"); NaN if it isn't one.
        #[qinvokable]
        #[cxx_name = "periodStart"]
        fn period_start(&self, day: &QString, from: &QString, to: &QString) -> f64;
        /// ... and its end, on the next day when not after the start.
        #[qinvokable]
        #[cxx_name = "periodEnd"]
        fn period_end(&self, day: &QString, from: &QString, to: &QString) -> f64;
    }

    impl cxx_qt::Threading for ExportLibrary {}
    impl cxx_qt::Threading for RecordingCoverage {}
}

use crate::cases::{self, Case, Export};
use crate::client_object::{http_json, success};
use crate::variant::to_variant;
use crate::{frigate, period, session};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QVariant};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::PathBuf;

#[derive(Default)]
pub struct ExportLibraryRust {
    version: QString,
    cases_available: bool,
    filter: QString,
    all_text: QString,
    unfiled_text: QString,
    rows: QVariant,
    filters: QVariant,
    choices: QVariant,
    filter_index: i32,
    case_name: QString,
    count: i32,
    loading: bool,
    any_in_progress: bool,
    downloading: bool,
    download_done: i32,
    download_total: i32,
    folder: QString,
    error: QString,
    exports: Vec<Export>,
    cases: Vec<Case>,
    /// The exports and cases have come at least once.
    loaded: bool,
    /// Bumped by each reload, so only the latest one's answer is kept.
    loads: u64,
}

/// Why a request failed, for showing: what Frigate said, or its status.
fn failure(status: i32, text: &str) -> String {
    match frigate::error_message(text) {
        m if !m.is_empty() && m.len() < 300 => m,
        _ if status == 0 => "Frigate did not answer.".to_owned(),
        _ => format!("Frigate answered HTTP {status}."),
    }
}

fn i32_of(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

impl qobject::ExportLibrary {
    pub fn set_version(mut self: Pin<&mut Self>, version: QString) {
        if self.version == version {
            return;
        }
        let available = cases::version_at_least(&version.to_string(), 0, 18);
        self.as_mut().rust_mut().version = version;
        self.as_mut().version_changed();
        self.as_mut().set_cases_available(available);
    }

    pub fn set_filter(mut self: Pin<&mut Self>, filter: QString) {
        if self.filter == filter {
            return;
        }
        self.as_mut().rust_mut().filter = filter;
        self.as_mut().filter_changed();
        self.show();
    }

    /// Work out what QML shows from the exports and cases held.
    fn show(mut self: Pin<&mut Self>) {
        let mut filter = self.filter.to_string();
        let known = filter.is_empty()
            || filter == cases::UNFILED
            || self.cases.iter().any(|c| c.id == filter);
        if !known && self.loaded && !self.loading {
            // The case is gone (deleted here or elsewhere): show them all.
            filter.clear();
            self.as_mut().rust_mut().filter = QString::default();
            self.as_mut().filter_changed();
        }
        let (all, unfiled) = (self.all_text.to_string(), self.unfiled_text.to_string());
        let rows = cases::rows(&self.exports, &self.cases, &filter);
        let filters = cases::filters(&self.exports, &self.cases, &all, &unfiled);
        let choices = cases::choices(&self.cases, &unfiled);
        let name = self
            .cases
            .iter()
            .find(|c| c.id == filter)
            .map_or(String::new(), |c| c.name.clone());
        let index = filters
            .iter()
            .position(|f| f["key"] == filter.as_str())
            .unwrap_or(0);
        let busy = self.exports.iter().any(|e| e.in_progress);
        self.as_mut().set_count(i32_of(rows.len()));
        self.as_mut().set_rows(to_variant(&Value::Array(rows)));
        self.as_mut()
            .set_filters(to_variant(&Value::Array(filters)));
        self.as_mut()
            .set_choices(to_variant(&Value::Array(choices)));
        self.as_mut().set_filter_index(i32_of(index));
        // A new model resets the combo box's index: set it again even when
        // it is the same.
        self.as_mut().filter_index_changed();
        self.as_mut().set_case_name(QString::from(name.as_str()));
        self.as_mut().set_any_in_progress(busy);
    }

    fn fail(mut self: Pin<&mut Self>, message: &str) {
        self.as_mut().set_error(QString::from(message));
        self.as_mut().failed();
    }

    pub fn reload(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().loads += 1;
        let load = self.loads;
        let with_cases = self.cases_available;
        self.as_mut().set_loading(true);
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let (status, text) = http_json("GET", "/api/exports", &Value::Null);
            let exports = success(status).then(|| {
                cases::parse_list::<Export>(&serde_json::from_str(&text).unwrap_or_default())
            });
            let found = if with_cases {
                let (s, t) = http_json("GET", "/api/cases", &Value::Null);
                success(s).then(|| {
                    cases::parse_list::<Case>(&serde_json::from_str(&t).unwrap_or_default())
                })
            } else {
                Some(Vec::new())
            };
            let message = failure(status, &text);
            let _ = qt_thread.queue(move |mut this| {
                if this.loads != load {
                    return;
                }
                this.as_mut().set_loading(false);
                match exports {
                    Some(exports) => {
                        let mut r = this.as_mut().rust_mut();
                        r.exports = exports;
                        if let Some(found) = found {
                            r.cases = found;
                            r.loaded = true;
                        }
                        this.as_mut().show();
                    }
                    None => this.fail(&format!("Could not list the exports: {message}")),
                }
            });
        });
    }

    /// Send a change to Frigate; reload on success, say why on failure.
    fn change(self: Pin<&mut Self>, method: &'static str, path: String, body: Value, what: String) {
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let (status, text) = http_json(method, &path, &body);
            let ok = success(status);
            let message = failure(status, &text);
            let _ = qt_thread.queue(move |mut this| {
                if !ok {
                    this.as_mut().fail(&format!("{what}: {message}"));
                }
                this.reload();
            });
        });
    }

    pub fn create_case(self: Pin<&mut Self>, name: &QString) {
        let name = name
            .to_string()
            .trim()
            .chars()
            .take(100)
            .collect::<String>();
        if name.is_empty() {
            return;
        }
        self.change(
            "POST",
            "/api/cases".into(),
            json!({ "name": name }),
            "Could not create the case".into(),
        );
    }

    pub fn rename_case(self: Pin<&mut Self>, id: &QString, name: &QString) {
        let name = name
            .to_string()
            .trim()
            .chars()
            .take(100)
            .collect::<String>();
        if name.is_empty() || id.is_empty() {
            return;
        }
        self.change(
            "PATCH",
            format!("/api/cases/{}", frigate::encode(&id.to_string())),
            json!({ "name": name }),
            "Could not rename the case".into(),
        );
    }

    pub fn delete_case(self: Pin<&mut Self>, id: &QString, with_exports: bool) {
        if id.is_empty() {
            return;
        }
        let also = if with_exports {
            "?delete_exports=true"
        } else {
            ""
        };
        self.change(
            "DELETE",
            format!("/api/cases/{}{also}", frigate::encode(&id.to_string())),
            Value::Null,
            "Could not delete the case".into(),
        );
    }

    pub fn file_export(self: Pin<&mut Self>, export_id: &QString, case_id: &QString) {
        if export_id.is_empty() {
            return;
        }
        let case = (!case_id.is_empty()).then(|| case_id.to_string());
        self.change(
            "POST",
            "/api/exports/reassign".into(),
            json!({ "ids": [export_id.to_string()], "export_case_id": case }),
            "Could not move the export".into(),
        );
    }

    pub fn rename_export(self: Pin<&mut Self>, export_id: &QString, name: &QString) {
        if export_id.is_empty() {
            return;
        }
        self.change(
            "PATCH",
            format!(
                "/api/export/{}/rename",
                frigate::encode(&export_id.to_string())
            ),
            json!({ "name": name.to_string() }),
            "Could not rename the export".into(),
        );
    }

    pub fn delete_export(self: Pin<&mut Self>, export_id: &QString) {
        if export_id.is_empty() {
            return;
        }
        self.change(
            "POST",
            "/api/exports/delete".into(),
            json!({ "ids": [export_id.to_string()] }),
            "Could not delete the export".into(),
        );
    }

    pub fn start_export(
        self: Pin<&mut Self>,
        camera: &QString,
        start: f64,
        end: f64,
        name: &QString,
        case_id: &QString,
    ) {
        if camera.is_empty() || !start.is_finite() || !end.is_finite() || end <= start {
            return self.fail("The export's end must come after its start.");
        }
        let path = format!(
            "/api/export/{}/start/{}/end/{}",
            frigate::encode(&camera.to_string()),
            frigate::whole_secs(start.floor()),
            frigate::whole_secs(end.ceil())
        );
        let mut body = json!({ "source": "recordings", "name": name.to_string() });
        if !case_id.is_empty() {
            body["export_case_id"] = json!(case_id.to_string());
        }
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let (status, text) = http_json("POST", &path, &body);
            let ok = success(status);
            let message = failure(status, &text);
            let _ = qt_thread.queue(move |mut this| {
                if ok {
                    this.as_mut().exported();
                    this.reload();
                } else {
                    this.fail(&format!("Could not start the export: {message}"));
                }
            });
        });
    }

    pub fn download_case(mut self: Pin<&mut Self>, case_id: &QString, folder: &QString) {
        if self.downloading {
            return;
        }
        let folder = folder.to_string();
        let dir = PathBuf::from(folder.strip_prefix("file://").unwrap_or(&folder));
        let taken: BTreeSet<String> = std::fs::read_dir(&dir)
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        let files = cases::case_files(&self.exports, &case_id.to_string(), &taken);
        if files.is_empty() {
            return self.fail("That case has no finished exports to save.");
        }
        self.as_mut().set_download_total(i32_of(files.len()));
        self.as_mut().set_download_done(0);
        self.as_mut().set_downloading(true);
        let url = QString::from(format!("file://{}", dir.display()).as_str());
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let mut failed = Vec::new();
            let mut shown = crate::taskbar::Download::new(files.len());
            for (n, (export, name)) in files.iter().enumerate() {
                let result = match session::current() {
                    None => Err("Not connected.".into()),
                    Some(s) => s.download_telling(
                        &frigate::file_path(&export.video_path),
                        &dir.join(name),
                        &mut |done, total| shown.report(done, total),
                    ),
                };
                shown.next_part();
                if let Err(e) = result {
                    failed.push(format!("{name} ({e})"));
                }
                let done = i32_of(n + 1);
                let _ = qt_thread.queue(move |this| this.set_download_done(done));
            }
            let _ = qt_thread.queue(move |mut this| {
                this.as_mut().set_downloading(false);
                this.as_mut().set_folder(url);
                if failed.is_empty() {
                    this.downloaded();
                } else {
                    this.fail(&format!("Could not save {}", failed.join(", ")));
                }
            });
        });
    }
}

#[derive(Default)]
pub struct RecordingCoverageRust {
    camera: QString,
    start: f64,
    end: f64,
    state: QString,
    covered: f64,
    length: f64,
    gaps: i32,
    /// Bumped by each change, so only the latest check's answer is kept.
    checks: u64,
}

impl qobject::RecordingCoverage {
    pub fn set_camera(mut self: Pin<&mut Self>, camera: QString) {
        if self.camera != camera {
            self.as_mut().rust_mut().camera = camera;
            self.as_mut().camera_changed();
            self.schedule();
        }
    }

    pub fn set_start(mut self: Pin<&mut Self>, start: f64) {
        if self.start.to_bits() != start.to_bits() {
            self.as_mut().rust_mut().start = start;
            self.as_mut().start_changed();
            self.schedule();
        }
    }

    pub fn set_end(mut self: Pin<&mut Self>, end: f64) {
        if self.end.to_bits() != end.to_bits() {
            self.as_mut().rust_mut().end = end;
            self.as_mut().end_changed();
            self.schedule();
        }
    }

    pub fn period_start(&self, day: &QString, from: &QString, to: &QString) -> f64 {
        period::local_period(&day.to_string(), &from.to_string(), &to.to_string()).0
    }

    pub fn period_end(&self, day: &QString, from: &QString, to: &QString) -> f64 {
        period::local_period(&day.to_string(), &from.to_string(), &to.to_string()).1
    }

    /// Check once every property set together has been set: next time round
    /// the event loop, and a moment later, so typing a time is one check.
    fn schedule(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().checks += 1;
        let check = self.checks;
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            let _ = qt_thread.queue(move |this| {
                if this.checks == check {
                    this.check(check);
                }
            });
        });
    }

    fn check(mut self: Pin<&mut Self>, check: u64) {
        let (camera, start, end) = (self.camera.to_string(), self.start, self.end);
        if camera.is_empty() || !start.is_finite() || !end.is_finite() || end <= start {
            self.as_mut().set_state(QString::default());
            return;
        }
        self.as_mut().set_state(QString::from("checking"));
        let path = format!(
            "/api/{}/recordings?after={}&before={}",
            frigate::encode(&camera),
            frigate::whole_secs(start.floor()),
            frigate::whole_secs(end.ceil())
        );
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let (status, text) = http_json("GET", &path, &Value::Null);
            let found = serde_json::from_str::<Value>(&text)
                .ok()
                .filter(|v| success(status) && v.is_array())
                .map(|v| cases::coverage(&v, start, end));
            let _ = qt_thread.queue(move |mut this| {
                if this.checks != check {
                    return;
                }
                let Some(c) = found else {
                    return this.set_state(QString::from("unknown"));
                };
                this.as_mut().set_covered(c.covered);
                this.as_mut().set_length(c.length);
                this.as_mut().set_gaps(c.gaps);
                this.as_mut().set_state(QString::from(c.state()));
            });
        });
    }
}
