#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    reason = "cxx-qt generates unsafe FFI glue and its bridge module takes no attribute"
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
        #[qproperty(QString, method)]
        #[qproperty(QString, path, READ, WRITE = set_path, NOTIFY)]
        #[qproperty(QVariant, body)]
        #[qproperty(bool, auto)]
        #[qproperty(QVariant, result)]
        #[qproperty(bool, ok)]
        #[qproperty(i32, status)]
        #[qproperty(bool, loading)]
        #[qproperty(QString, error)]
        type FrigateRequest = super::FrigateRequestRust;

        #[cxx_name = "setPath"]
        fn set_path(self: Pin<&mut Self>, path: QString);

        #[qinvokable]
        fn send(self: Pin<&mut Self>);

        #[qinvokable]
        #[cxx_name = "sendTo"]
        fn send_to(self: Pin<&mut Self>, method: &QString, path: &QString, body: &QVariant);

        #[qsignal]
        fn finished(self: Pin<&mut Self>, ok: bool, result: QVariant);

    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, method)]
        #[qproperty(QString, path)]
        #[qproperty(QVariant, body)]
        #[qproperty(bool, running)]
        #[qproperty(QVariant, last)]
        #[qproperty(bool, ok)]
        #[qproperty(QVariant, result)]
        #[qproperty(QString, error)]
        type FrigateStream = super::FrigateStreamRust;

        #[qinvokable]
        fn start(self: Pin<&mut Self>);

        #[qinvokable]
        fn stop(self: Pin<&mut Self>);

        #[qsignal]
        fn line(self: Pin<&mut Self>, value: QVariant);

        #[qsignal]
        fn finished(self: Pin<&mut Self>, ok: bool, result: QVariant, error: QString);

    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, path)]
        #[qproperty(QString, dest)]
        #[qproperty(bool, running)]
        #[qproperty(bool, ok)]
        #[qproperty(QString, url)]
        #[qproperty(QString, error)]
        type FrigateDownload = super::FrigateDownloadRust;

        #[qinvokable]
        fn start(self: Pin<&mut Self>);

        #[qsignal]
        fn finished(self: Pin<&mut Self>, ok: bool, url: QString);
    }

    impl cxx_qt::Threading for FrigateRequest {}
    impl cxx_qt::Threading for FrigateStream {}
    impl cxx_qt::Threading for FrigateDownload {}
}

use crate::client_object::{cache_dir, http_json, success};
use crate::frigate;
use crate::session::{self, BoxError, Session};
use crate::variant::{from_variant, to_variant};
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
    latest_sent: u64,
}

fn method_or_get(method: &QString) -> String {
    match method.to_string().trim().to_uppercase() {
        m if m.is_empty() => "GET".to_owned(),
        m => m,
    }
}

fn json_or_text(text: &str) -> Value {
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
            self.send_once_qml_has_set_every_property();
        }
    }

    fn send_once_qml_has_set_every_property(&self) {
        let _ = self.qt_thread().queue(|this| {
            if this.rust().auto && !this.rust().path.is_empty() {
                this.send();
            }
        });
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
        self.as_mut().rust_mut().latest_sent += 1;
        let sent = self.rust().latest_sent;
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
            let value = json_or_text(&text);
            let _ = qt_thread.queue(move |mut this| {
                let newer_one_sent = this.rust().latest_sent != sent;
                if newer_one_sent {
                    return;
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
    stop_at_next_line: Option<Arc<AtomicBool>>,
}

impl qobject::FrigateStream {
    fn is_reading(&self, stream: &Arc<AtomicBool>) -> bool {
        self.rust()
            .stop_at_next_line
            .as_ref()
            .is_some_and(|s| Arc::ptr_eq(s, stream))
    }

    pub fn start(mut self: Pin<&mut Self>) {
        self.as_mut().stop();
        let stop = Arc::new(AtomicBool::new(false));
        self.as_mut().rust_mut().stop_at_next_line = Some(stop.clone());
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
                let value = json_or_text(&text);
                let _ = qt_thread.queue(move |mut this| {
                    let another_started = !this.is_reading(&current);
                    if another_started {
                        return;
                    }
                    let (result, error) = (to_variant(&value), QString::from(error.as_str()));
                    this.as_mut().rust_mut().stop_at_next_line = None;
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
            let wait = Some(session::GENERATIVE_AI_WAIT);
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
                    if this.is_reading(&current) {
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
        if let Some(stop) = &self.rust().stop_at_next_line {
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

pub fn download(
    path: &str,
    dest_or_empty_for_cache: &str,
    fetch: impl FnOnce(&Session, &Path) -> Result<(), BoxError>,
) -> (bool, String) {
    let dest = if dest_or_empty_for_cache.is_empty() {
        cache_file(path)
    } else {
        let dest = dest_or_empty_for_cache;
        PathBuf::from(dest.strip_prefix("file://").unwrap_or(dest))
    };
    let result = match session::current() {
        None => Err("Not connected.".into()),
        Some(_) if dest.starts_with(cache_dir()) && dest.exists() => Ok(()),
        Some(s) => fetch(&s, &dest),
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
        assert_eq!(json_or_text(""), Value::Null);
        assert_eq!(json_or_text(r#"{"a": 1}"#), serde_json::json!({"a": 1}));
        assert_eq!(json_or_text("plain"), Value::String("plain".into()));
        assert_eq!(method_or_get(&QString::from(" post ")), "POST");
        assert_eq!(method_or_get(&QString::default()), "GET");
    }

    #[test]
    fn cache_files_are_named_after_the_path_to_be_found_again() {
        let f = cache_file("/api/events/1.2/snapshot.jpg?x=1");
        assert_eq!(
            f.file_name().unwrap().to_str().unwrap(),
            "_api_events_1.2_snapshot.jpg_x_1"
        );
    }
}
