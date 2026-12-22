//! `DragFile`: a clip or picture being dragged out of Perch. The app it is
//! dropped on opens the file at once, and Qt Quick's drags fix their data
//! when they start, so the file is fetched once something is dragged and
//! the drag to other apps starts when it is in. Files go in the cache's
//! share folder, under readable names, and are cleared out after a day.
//!
//! A sandboxed app cannot open a file by its path. For those the drag also
//! carries a key from the desktop's file transfer portal, with which they
//! get the file through the portal; KDE's and GTK's toolkits ask for it.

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
        include!("cxx-qt-lib/qmap.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// The file is on its way.
        #[qproperty(bool, loading)]
        /// Why it did not come, or "".
        #[qproperty(QString, error)]
        /// The drag's data: MIME type to text.
        #[qproperty(QMap_QString_QVariant, mime)]
        type DragFile = super::DragFileRust;

        /// A tracked object's clip, or its snapshot if it has none or
        /// `picture` asks for it. `camera` is the name to show.
        #[qinvokable]
        #[cxx_name = "trackedObject"]
        fn tracked_object(self: Pin<&mut Self>, event: &QVariant, camera: &QString, picture: bool);

        /// A review item's clip; `what` was seen, in words.
        #[qinvokable]
        #[cxx_name = "reviewItem"]
        fn review_item(self: Pin<&mut Self>, item: &QVariant, camera: &QString, what: &QString);

        /// An export's video, at `path`.
        #[qinvokable]
        fn exported(self: Pin<&mut Self>, path: &QString, id: &QString, name: &QString);

        /// The drag is over: the portal's offer ends soon.
        #[qinvokable]
        fn done(self: Pin<&mut Self>);

        /// It is here (`mime`), or could not be fetched (`error`).
        #[qsignal]
        fn ready(self: Pin<&mut Self>);
    }

    impl cxx_qt::Threading for DragFile {}
}

use crate::client_object::{prune_shared, safe_file_name, share_dir};
use crate::variant::{from_variant, QVariantMap};
use crate::{frigate, session};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QDateTime, QString, QVariant};
use dbus::arg::{OwnedFd, PropMap, Variant};
use dbus::channel::{BusType, Channel};
use dbus::Message;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

/// How long after the drop the other app may ask the portal for the file.
const HANDOVER: Duration = Duration::from_secs(30);
/// How long the portal has for each call.
const PORTAL: Duration = Duration::from_secs(1);

/// The files being fetched, so that none is fetched twice at once.
static FETCHING: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

#[derive(Default)]
pub struct DragFileRust {
    loading: bool,
    error: QString,
    mime: QVariantMap,
    /// Bumped by each drag: only the latest one's file is announced.
    sent: u64,
    /// Dropped when the drag is over, which ends the portal's offer.
    transfer: Option<mpsc::Sender<()>>,
}

/// Something on Frigate to hand to another app as a file.
#[derive(Debug, PartialEq)]
struct Source {
    path: String,
    /// The folder in the share folder that is its own, so files of the
    /// same name don't meet.
    folder: String,
    name: String,
    /// It is still being recorded: a copy fetched before may be short.
    growing: bool,
}

/// "Front Door Person 2026-12-20 14-05-12.mp4"
fn name(camera: &str, what: &str, start: f64, extension: &str) -> String {
    let now = QDateTime::current_date_time();
    let then = now.add_secs(frigate::whole_secs(start) - QDateTime::current_secs_since_epoch());
    let time = then.date().format(&QString::from("yyyy-MM-dd")).to_string()
        + " "
        + &then.time().format(&QString::from("HH-mm-ss")).to_string();
    let words: Vec<&str> = [camera, what, &time]
        .into_iter()
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .collect();
    safe_file_name(&format!(
        "{}.{extension}",
        words.join(" ").replace(", ", " ")
    ))
}

fn event_source(event: &Value, camera: &str, picture: bool) -> Option<Source> {
    let id = event["id"].as_str()?;
    let clip = frigate::truthy(&event["has_clip"]);
    let snapshot = frigate::truthy(&event["has_snapshot"]);
    let (file, extension) = match (clip && !(picture && snapshot), snapshot) {
        (true, _) => ("clip.mp4", "mp4"),
        (false, true) => ("snapshot.jpg?bbox=1", "jpg"),
        (false, false) => return None,
    };
    let label = frigate::label_name(event["label"].as_str().unwrap_or_default());
    Some(Source {
        path: format!("/api/events/{}/{file}", frigate::encode(id)),
        folder: safe_file_name(id),
        name: name(
            camera,
            &label,
            event["start_time"].as_f64().unwrap_or(0.0),
            extension,
        ),
        growing: event.get("end_time").is_some_and(Value::is_null),
    })
}

fn review_source(item: &Value, camera: &str, what: &str) -> Option<Source> {
    let id = item["id"].as_str()?;
    Some(Source {
        path: format!("/api/review/{}/clip.mp4", frigate::encode(id)),
        folder: safe_file_name(id),
        name: name(
            camera,
            what,
            item["start_time"].as_f64().unwrap_or(0.0),
            "mp4",
        ),
        growing: item["end_time"].is_null(),
    })
}

/// A file's `file://` URL, with what a URL may not hold encoded.
fn file_url(file: &Path) -> String {
    let path = file.to_string_lossy();
    let parts: Vec<String> = path.split('/').map(frigate::encode).collect();
    format!("file://{}", parts.join("/"))
}

/// The drag's data by MIME type: the file's URL, and the portal's key if
/// there is one.
fn mime(file: &Path, key: Option<&str>) -> Vec<(&'static str, String)> {
    let mut data = vec![("text/uri-list", format!("{}\r\n", file_url(file)))];
    if let Some(key) = key {
        data.push(("application/vnd.portal.filetransfer", key.to_owned()));
    }
    data
}

/// Fetch `source`, unless it is in the share folder already.
fn fetch(source: &Source) -> Result<PathBuf, session::BoxError> {
    let session = session::current().ok_or("Not connected.")?;
    prune_shared();
    let dest = share_dir().join(&source.folder).join(&source.name);
    // Dragged again before the first fetch was done: wait for that one.
    while !crate::sync::lock(&FETCHING).insert(dest.clone()) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let done = if dest.exists() && !source.growing {
        Ok(())
    } else {
        session.download(&source.path, &dest)
    };
    crate::sync::lock(&FETCHING).remove(&dest);
    done.map(|()| dest)
}

/// Offer `file` through the desktop's file transfer portal: the key that
/// gets it. The offer stands until the returned connection is dropped.
fn offer(file: &Path) -> Result<(String, Channel), session::BoxError> {
    let bus = Channel::get_private(BusType::Session)?;
    let call = |method: &str| {
        Message::new_method_call(
            "org.freedesktop.portal.Documents",
            "/org/freedesktop/portal/documents",
            "org.freedesktop.portal.FileTransfer",
            method,
        )
    };
    // Kept until the end: some apps read it as the pointer passes over.
    let mut options = PropMap::new();
    options.insert("autostop".to_owned(), Variant(Box::new(false)));
    let started = bus.send_with_reply_and_block(call("StartTransfer")?.append1(options), PORTAL)?;
    let key: String = started.read1()?;
    let files = vec![OwnedFd::from(std::fs::File::open(file)?)];
    bus.send_with_reply_and_block(
        call("AddFiles")?.append3(key.as_str(), files, PropMap::new()),
        PORTAL,
    )?;
    Ok((key, bus))
}

impl qobject::DragFile {
    pub fn tracked_object(self: Pin<&mut Self>, event: &QVariant, camera: &QString, picture: bool) {
        self.start(event_source(
            &from_variant(event),
            &camera.to_string(),
            picture,
        ));
    }

    pub fn review_item(self: Pin<&mut Self>, item: &QVariant, camera: &QString, what: &QString) {
        self.start(review_source(
            &from_variant(item),
            &camera.to_string(),
            &what.to_string(),
        ));
    }

    pub fn exported(self: Pin<&mut Self>, path: &QString, id: &QString, name: &QString) {
        self.start(Some(Source {
            path: path.to_string(),
            folder: safe_file_name(&id.to_string()),
            name: safe_file_name(&format!("{name}.mp4")),
            growing: false,
        }));
    }

    pub fn done(self: Pin<&mut Self>) {
        self.rust_mut().transfer = None;
    }

    fn start(mut self: Pin<&mut Self>, source: Option<Source>) {
        let Some(source) = source else { return };
        self.as_mut().rust_mut().sent += 1;
        let sent = self.rust().sent;
        let (transfer, ended) = mpsc::channel();
        self.as_mut().rust_mut().transfer = Some(transfer);
        self.as_mut().set_error(QString::default());
        self.as_mut().set_loading(true);
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let fetched = fetch(&source);
            let offered = fetched.as_ref().ok().and_then(|file| {
                offer(file)
                    .inspect_err(|e| log::debug!("no file transfer portal: {e}"))
                    .ok()
            });
            let key = offered.as_ref().map(|(key, _)| key.as_str());
            let result = match &fetched {
                Ok(file) => Ok(mime(file, key)),
                Err(e) => Err(e.to_string()),
            };
            let _ = qt_thread.queue(move |mut this| {
                if this.rust().sent != sent {
                    return;
                }
                match result {
                    Ok(data) => {
                        let mut map = QVariantMap::default();
                        for (kind, text) in data {
                            map.insert(
                                QString::from(kind),
                                QVariant::from(&QString::from(text.as_str())),
                            );
                        }
                        this.as_mut().set_mime(map);
                    }
                    Err(e) => this.as_mut().set_error(QString::from(e.as_str())),
                }
                this.as_mut().set_loading(false);
                this.ready();
            });
            // The portal takes the offer back when its connection closes.
            if offered.is_some() {
                let _ = ended.recv();
                std::thread::sleep(HANDOVER);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn event() -> Value {
        json!({"id": "1797896318.206528-54cc71", "label": "school_bus", "start_time": 0.0,
               "end_time": 9.0, "has_clip": true, "has_snapshot": true})
    }

    #[test]
    fn a_tracked_objects_clip_or_picture() {
        let source = event_source(&event(), "Front Door", false).unwrap();
        assert_eq!(source.path, "/api/events/1797896318.206528-54cc71/clip.mp4");
        assert_eq!(source.folder, "1797896318.206528-54cc71");
        assert!(source.name.starts_with("Front Door School bus 19"));
        assert_eq!(
            source.name.len(),
            "Front Door School bus 1970-01-01 00-00-00.mp4".len()
        );
        assert!(!source.growing);
        let picture = event_source(&event(), "Front Door", true).unwrap();
        assert!(picture.path.ends_with("/snapshot.jpg?bbox=1"));
        assert_eq!(picture.name, source.name.replace(".mp4", ".jpg"));

        let mut only = event();
        only["has_clip"] = json!(false);
        assert_eq!(event_source(&only, "Front Door", false), Some(picture));
        only["has_snapshot"] = json!(false);
        assert_eq!(event_source(&only, "Front Door", true), None);
        only["has_clip"] = json!(true);
        assert!(event_source(&only, "x", true)
            .unwrap()
            .path
            .ends_with("clip.mp4"));
    }

    #[test]
    fn a_review_items_clip() {
        let item = json!({"id": "1.5-abc", "start_time": 0.0, "end_time": null});
        let source = review_source(&item, "Côté / Porte", "Person, Dog").unwrap();
        assert_eq!(source.path, "/api/review/1.5-abc/clip.mp4");
        assert!(
            source.name.starts_with("Côté _ Porte Person Dog 19"),
            "{}",
            source.name
        );
        assert!(source.growing);
        assert_eq!(review_source(&Value::Null, "", ""), None);
    }

    #[test]
    fn the_drags_data() {
        let file = Path::new("/home/a b/ü#1.mp4");
        let url = (
            "text/uri-list",
            "file:///home/a%20b/%C3%BC%231.mp4\r\n".to_owned(),
        );
        assert_eq!(mime(file, None), std::slice::from_ref(&url));
        let portal = ("application/vnd.portal.filetransfer", "k".to_owned());
        assert_eq!(mime(file, Some("k")), [url, portal]);
    }
}
