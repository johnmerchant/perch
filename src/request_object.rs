//! QML elements for talking to Frigate without JavaScript callbacks:
//!
//! - `FrigateRequest` sends a request and holds the answer as a property,
//!   parsed: bind to `result`. With `auto`, it sends whenever `path`
//!   changes, so a page's data follows its filters.
//! - `FrigateStream` reads an answer that comes a line of JSON at a time
//!   (Frigate's chat), as a `line` signal per line.
//! - `FrigateDownload` saves a file from Frigate and gives its local URL.
//!
//! They use the session `FrigateClient` connected; requests run on
//! background threads and their answers are queued to the Qt thread.

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module, so the crate's
// `unsafe_code = "deny"` is lifted for this file only.
#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns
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
        /// GET, POST, PUT, DELETE; GET when empty.
        #[qproperty(QString, method)]
        /// The path on Frigate, with its query.
        #[qproperty(QString, path, READ, WRITE = set_path, NOTIFY)]
        /// A JSON body (an object or array from QML); none when undefined.
        #[qproperty(QVariant, body)]
        /// Send whenever `path` changes (and is not empty).
        #[qproperty(bool, auto)]
        /// The answer, parsed: an object, array, string or number. On
        /// failure, what Frigate said, parsed if it was JSON.
        #[qproperty(QVariant, result)]
        /// The last answer was a success (2xx).
        #[qproperty(bool, ok)]
        /// Its HTTP status; 0 when there was no answer.
        #[qproperty(i32, status)]
        /// A request is on its way.
        #[qproperty(bool, loading)]
        /// Why the last request failed, for showing; "" on success.
        #[qproperty(QString, error)]
        type FrigateRequest = super::FrigateRequestRust;

        #[cxx_name = "setPath"]
        fn set_path(self: Pin<&mut Self>, path: QString);

        /// Send `method` to `path` with `body`, now.
        #[qinvokable]
        fn send(self: Pin<&mut Self>);

        /// Send a one-off request, as `send` with these instead of the
        /// properties: for actions (delete this, mark that).
        #[qinvokable]
        #[cxx_name = "sendTo"]
        fn send_to(self: Pin<&mut Self>, method: &QString, path: &QString, body: &QVariant);

        /// The answer came: `result` and `ok` are set.
        #[qsignal]
        fn finished(self: Pin<&mut Self>, ok: bool, result: QVariant);

    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, method)]
        #[qproperty(QString, path)]
        #[qproperty(QVariant, body)]
        /// An answer is coming in.
        #[qproperty(bool, running)]
        /// The latest line, parsed.
        #[qproperty(QVariant, last)]
        /// The last answer came to its end.
        #[qproperty(bool, ok)]
        /// When it did not: what Frigate said, parsed if it was JSON.
        #[qproperty(QVariant, result)]
        /// ... and why, for showing.
        #[qproperty(QString, error)]
        type FrigateStream = super::FrigateStreamRust;

        /// Send the request; each line of the answer comes as `line`.
        #[qinvokable]
        fn start(self: Pin<&mut Self>);

        /// Stop reading at the next line; `finished` follows, not ok.
        #[qinvokable]
        fn stop(self: Pin<&mut Self>);

        /// A line of the answer, parsed.
        #[qsignal]
        fn line(self: Pin<&mut Self>, value: QVariant);

        /// The answer ended. When the request was refused, `result` is
        /// what Frigate said, parsed if it was JSON; `error` is for showing.
        #[qsignal]
        fn finished(self: Pin<&mut Self>, ok: bool, result: QVariant, error: QString);

    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// The path on Frigate.
        #[qproperty(QString, path)]
        /// Where to save it: a file:// URL or path; the cache when empty.
        #[qproperty(QString, dest)]
        #[qproperty(bool, running)]
        /// The last download was saved.
        #[qproperty(bool, ok)]
        /// Where: the local file:// URL.
        #[qproperty(QString, url)]
        /// Why it was not, for showing.
        #[qproperty(QString, error)]
        type FrigateDownload = super::FrigateDownloadRust;

        #[qinvokable]
        fn start(self: Pin<&mut Self>);

        /// Saved (`url` is the local file:// URL) or not (`url` says why).
        #[qsignal]
        fn finished(self: Pin<&mut Self>, ok: bool, url: QString);
    }

    impl cxx_qt::Threading for FrigateRequest {}
    impl cxx_qt::Threading for FrigateStream {}
    impl cxx_qt::Threading for FrigateDownload {}
}

use crate::client_object::{cache_dir, http_json, success};
use crate::variant::{from_variant, to_variant};
use crate::session::{self, BoxError, Session};
use crate::frigate;
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QVariant};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Default)]
pub struct FrigateRequestRust {
    method: QString,
    path: QString,
    body: QVariant,
    auto: bool,
    result: QVariant,
    ok: bool,
    status: i32,
    loading: bool,
    error: QString,
    /// Bumped by each request, so only the latest one's answer is kept.
    sent: u64,
}

fn method_or_get(method: &QString) -> String {
    match method.to_string().trim().to_uppercase() {
        m if m.is_empty() => "GET".to_owned(),
        m => m,
    }
}

/// An answer's text as a value: parsed JSON, else the text itself.
fn parse(text: &str) -> Value {
    if text.trim().is_empty() {
        return Value::Null;
    }
    serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_owned()))
}

impl qobject::FrigateRequest {
    pub fn set_path(mut self: Pin<&mut Self>, path: QString) {
        if self.rust().path == path {
            return;
        }
        self.as_mut().rust_mut().path = path;
        self.as_mut().path_changed();
        if self.rust().auto {
            // Next time round the event loop, when every property a QML
            // declaration sets is set.
            let qt_thread = self.qt_thread();
            let _ = qt_thread.queue(|this| {
                if this.rust().auto && !this.rust().path.is_empty() {
                    this.send();
                }
            });
        }
    }

    pub fn send(self: Pin<&mut Self>) {
        let method = self.rust().method.clone();
        let path = self.rust().path.clone();
        let body = self.rust().body.clone();
        self.send_to(&method, &path, &body);
    }

    pub fn send_to(mut self: Pin<&mut Self>, method: &QString, path: &QString, body: &QVariant) {
        let method = method_or_get(method);
        let path = path.to_string();
        let body = from_variant(body);
        self.as_mut().rust_mut().sent += 1;
        let sent = self.rust().sent;
        self.as_mut().set_loading(true);
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let (status, text) = http_json(&method, &path, &body);
            let ok = success(status);
            let error = if ok {
                String::new()
            } else if status == 0 {
                text.clone()
            } else {
                match frigate::error_message(&text) {
                    m if m.is_empty() => format!("Frigate answered HTTP {status}."),
                    m => m,
                }
            };
            let value = parse(&text);
            let _ = qt_thread.queue(move |mut this| {
                if this.rust().sent != sent {
                    return; // a newer request is on its way
                }
                let result = to_variant(&value);
                this.as_mut().set_status(status);
                this.as_mut().set_error(QString::from(error.as_str()));
                this.as_mut().set_result(result.clone());
                this.as_mut().set_ok(ok);
                this.as_mut().set_loading(false);
                this.as_mut().finished(ok, result);
            });
        });
    }
}

#[derive(Default)]
pub struct FrigateStreamRust {
    method: QString,
    path: QString,
    body: QVariant,
    running: bool,
    last: QVariant,
    ok: bool,
    result: QVariant,
    error: QString,
    stop: Option<Arc<AtomicBool>>,
}

impl qobject::FrigateStream {
    pub fn start(mut self: Pin<&mut Self>) {
        self.as_mut().stop();
        let stop = Arc::new(AtomicBool::new(false));
        self.as_mut().rust_mut().stop = Some(stop.clone());
        let method = method_or_get(self.method());
        let path = self.path().to_string();
        let body = from_variant(self.body());
        self.as_mut().set_last(QVariant::default());
        self.as_mut().set_result(QVariant::default());
        self.as_mut().set_error(QString::default());
        self.as_mut().set_ok(false);
        self.as_mut().set_running(true);
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            use std::io::BufRead;
            let current = stop.clone();
            let finish = |ok: bool, text: String| {
                let error = if ok {
                    String::new()
                } else {
                    frigate::error_message(&text)
                };
                let value = parse(&text);
                let _ = qt_thread.queue(move |mut this| {
                    if !this
                        .rust()
                        .stop
                        .as_ref()
                        .is_some_and(|s| Arc::ptr_eq(s, &current))
                    {
                        return; // stopped, and another started
                    }
                    let (result, error) = (to_variant(&value), QString::from(error.as_str()));
                    this.as_mut().rust_mut().stop = None;
                    this.as_mut().set_ok(ok);
                    this.as_mut().set_result(result.clone());
                    this.as_mut().set_error(error.clone());
                    this.as_mut().set_running(false);
                    this.as_mut().finished(ok, result, error);
                });
            };
            let Some(s) = session::current() else {
                return finish(false, "Not connected.".to_owned());
            };
            let body = (!body.is_null()).then(|| body.to_string());
            let wait = Some(std::time::Duration::from_secs(300));
            let mut r = match s.send_waiting(
                &method,
                &path,
                body.as_deref().map(str::as_bytes),
                &[],
                wait,
            ) {
                Ok(r) => r,
                Err(e) => return finish(false, e.to_string()),
            };
            if !r.status().is_success() {
                let status = r.status().as_u16();
                let text = r.body_mut().read_to_string().unwrap_or_default();
                let text = if text.trim().is_empty() {
                    format!("Frigate answered HTTP {status}.")
                } else {
                    text
                };
                return finish(false, text);
            }
            let reader =
                std::io::BufReader::new(r.body_mut().with_config().limit(u64::MAX).reader());
            for line in reader.lines() {
                if stop.load(Ordering::Relaxed) {
                    return finish(false, "Stopped.".to_owned());
                }
                let Ok(line) = line else {
                    return finish(false, "The answer was cut off.".to_owned());
                };
                let Ok(value) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let current = stop.clone();
                let _ = qt_thread.queue(move |mut this| {
                    if this
                        .rust()
                        .stop
                        .as_ref()
                        .is_some_and(|s| Arc::ptr_eq(s, &current))
                    {
                        let value = to_variant(&value);
                        this.as_mut().set_last(value.clone());
                        this.as_mut().line(value);
                    }
                });
            }
            finish(true, String::new());
        });
    }

    pub fn stop(self: Pin<&mut Self>) {
        if let Some(stop) = &self.rust().stop {
            // It finishes, not ok, at its next line.
            stop.store(true, Ordering::Relaxed);
        }
    }
}

#[derive(Default)]
pub struct FrigateDownloadRust {
    path: QString,
    dest: QString,
    running: bool,
    ok: bool,
    url: QString,
    error: QString,
}

/// A cache file named after the path, so a repeat download is free.
pub fn cache_file(path: &str) -> PathBuf {
    let name: String = path
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    cache_dir().join(name)
}

/// Download `path` with `get` to `dest`, or when that is "" to a cache file
/// (at once, if it is there already): whether it worked, and the file's URL
/// or what went wrong.
pub fn download(
    path: &str,
    dest: &str,
    get: impl FnOnce(&Session, &Path) -> Result<(), BoxError>,
) -> (bool, String) {
    let dest = if dest.is_empty() {
        cache_file(path)
    } else {
        PathBuf::from(dest.strip_prefix("file://").unwrap_or(dest))
    };
    let result = match session::current() {
        None => Err("Not connected.".into()),
        Some(_) if dest.starts_with(cache_dir()) && dest.exists() => Ok(()),
        Some(s) => get(&s, &dest),
    };
    match result {
        Ok(()) => (true, format!("file://{}", dest.display())),
        Err(e) => (false, e.to_string()),
    }
}

impl qobject::FrigateDownload {
    pub fn start(mut self: Pin<&mut Self>) {
        let path = self.path().to_string();
        let dest = self.dest().to_string();
        self.as_mut().set_running(true);
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let (ok, text) = download(&path, &dest, |s, dest| {
                let shown = crate::taskbar::Download::new(1);
                s.download_telling(&path, dest, &mut |done, total| shown.report(done, total))
            });
            let _ = qt_thread.queue(move |mut this| {
                let text = QString::from(text.as_str());
                this.as_mut().set_ok(ok);
                this.as_mut()
                    .set_url(if ok { text.clone() } else { QString::default() });
                this.as_mut()
                    .set_error(if ok { QString::default() } else { text.clone() });
                this.as_mut().set_running(false);
                this.as_mut().finished(ok, text);
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_parse_as_json_or_text() {
        assert_eq!(parse(""), Value::Null);
        assert_eq!(parse(r#"{"a": 1}"#), serde_json::json!({"a": 1}));
        assert_eq!(parse("plain"), Value::String("plain".into()));
        assert_eq!(method_or_get(&QString::from(" post ")), "POST");
        assert_eq!(method_or_get(&QString::default()), "GET");
    }

    #[test]
    fn cache_files_are_named_after_the_path() {
        let f = cache_file("/api/events/1.2/snapshot.jpg?x=1");
        assert_eq!(
            f.file_name().unwrap().to_str().unwrap(),
            "_api_events_1.2_snapshot.jpg_x_1"
        );
    }
}
