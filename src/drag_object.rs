#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    reason = "cxx-qt generates unsafe FFI glue and takes no attribute on the bridge module"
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
        #[qproperty(bool, loading)]
        #[qproperty(QString, error)]
        #[qproperty(QMap_QString_QVariant, mime)]
        type DragFile = super::DragFileRust;

        #[qinvokable]
        #[cxx_name = "trackedObject"]
        fn tracked_object(self: Pin<&mut Self>, event: &QVariant, camera: &QString, picture: bool);

        #[qinvokable]
        #[cxx_name = "reviewItem"]
        fn review_item(self: Pin<&mut Self>, item: &QVariant, camera: &QString, what: &QString);

        #[qinvokable]
        fn exported(self: Pin<&mut Self>, path: &QString, id: &QString, name: &QString);

        #[qinvokable]
        fn done(self: Pin<&mut Self>);

        #[qsignal]
        fn ready(self: Pin<&mut Self>);
    }

    impl cxx_qt::Threading for DragFile {}
}

use crate::bus::{At, Bus};
use crate::client_object::{prune_shared, safe_file_name, share_dir};
use crate::variant::{from_variant, QVariantMap};
use crate::{frigate, session};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QDateTime, QString, QVariant};
use dbus::arg::{OwnedFd, PropMap, Variant};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

const OFFER_OUTLASTS_DROP_BY: Duration = Duration::from_secs(30);
const PORTAL_ANSWERS_WITHIN: Duration = Duration::from_secs(1);

static FETCHING: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

#[derive(Default)]
pub struct DragFileRust {
    loading: bool,
    error: QString,
    mime: QVariantMap,
    latest_drag: u64,
    dropped_when_over: Option<mpsc::Sender<()>>,
}

#[derive(Debug, PartialEq)]
struct Source {
    path: String,
    own_folder: String,
    name: String,
    still_recording: bool,
}

fn file_name(camera: &str, what: &str, start: f64, extension: &str) -> String {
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
        own_folder: safe_file_name(id),
        name: file_name(
            camera,
            &label,
            event["start_time"].as_f64().unwrap_or(0.0),
            extension,
        ),
        still_recording: event.get("end_time").is_some_and(Value::is_null),
    })
}

fn review_source(item: &Value, camera: &str, what: &str) -> Option<Source> {
    let id = item["id"].as_str()?;
    Some(Source {
        path: format!("/api/review/{}/clip.mp4", frigate::encode(id)),
        own_folder: safe_file_name(id),
        name: file_name(
            camera,
            what,
            item["start_time"].as_f64().unwrap_or(0.0),
            "mp4",
        ),
        still_recording: item["end_time"].is_null(),
    })
}

fn file_url(file: &Path) -> String {
    let path = file.to_string_lossy();
    let parts: Vec<String> = path.split('/').map(frigate::encode).collect();
    format!("file://{}", parts.join("/"))
}

fn mime(file: &Path, portal_key: Option<&str>) -> Vec<(&'static str, String)> {
    let mut data = vec![("text/uri-list", format!("{}\r\n", file_url(file)))];
    if let Some(key) = portal_key {
        data.push(("application/vnd.portal.filetransfer", key.to_owned()));
    }
    data
}

fn wait_for_the_same_fetch(dest: &Path) {
    while !crate::sync::lock(&FETCHING).insert(dest.to_owned()) {
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn fetch_unless_shared_already(source: &Source) -> Result<PathBuf, session::BoxError> {
    let session = session::current().ok_or("Not connected.")?;
    prune_shared();
    let dest = share_dir().join(&source.own_folder).join(&source.name);
    wait_for_the_same_fetch(&dest);
    let done = if dest.exists() && !source.still_recording {
        Ok(())
    } else {
        session.download(&source.path, &dest)
    };
    crate::sync::lock(&FETCHING).remove(&dest);
    done.map(|()| dest)
}

struct PortalOffer {
    key: String,
    _stands_while_connected: Bus,
}

fn offer_to_sandboxed_apps(file: &Path) -> Result<PortalOffer, session::BoxError> {
    let portal = At {
        service: "org.freedesktop.portal.Documents",
        path: "/org/freedesktop/portal/documents",
        interface: "org.freedesktop.portal.FileTransfer",
    };
    let bus = Bus::session()?;
    let mut options = PropMap::new();
    let ends_when_first_read = false;
    options.insert(
        "autostop".to_owned(),
        Variant(Box::new(ends_when_first_read)),
    );
    let started = bus.call(
        portal.method("StartTransfer")?.append1(options),
        PORTAL_ANSWERS_WITHIN,
    )?;
    let key: String = started.read1()?;
    let files = vec![OwnedFd::from(std::fs::File::open(file)?)];
    let add = portal
        .method("AddFiles")?
        .append3(key.as_str(), files, PropMap::new());
    bus.call(add, PORTAL_ANSWERS_WITHIN)?;
    Ok(PortalOffer {
        key,
        _stands_while_connected: bus,
    })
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
            own_folder: safe_file_name(&id.to_string()),
            name: safe_file_name(&format!("{name}.mp4")),
            still_recording: false,
        }));
    }

    pub fn done(self: Pin<&mut Self>) {
        self.rust_mut().dropped_when_over = None;
    }

    fn start(mut self: Pin<&mut Self>, source: Option<Source>) {
        let Some(source) = source else { return };
        self.as_mut().rust_mut().latest_drag += 1;
        let latest_drag = self.rust().latest_drag;
        let (transfer, drag_is_over) = mpsc::channel();
        self.as_mut().rust_mut().dropped_when_over = Some(transfer);
        self.as_mut().set_error(QString::default());
        self.as_mut().set_loading(true);
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let fetched = fetch_unless_shared_already(&source);
            let offered = fetched.as_ref().ok().and_then(|file| {
                offer_to_sandboxed_apps(file)
                    .inspect_err(|e| log::debug!("no file transfer portal: {e}"))
                    .ok()
            });
            let key = offered.as_ref().map(|offer| offer.key.as_str());
            let result = match &fetched {
                Ok(file) => Ok(mime(file, key)),
                Err(e) => Err(e.to_string()),
            };
            let _ = qt_thread.queue(move |mut this| {
                if this.rust().latest_drag != latest_drag {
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
            if let Some(offer) = offered {
                let _ = drag_is_over.recv();
                std::thread::sleep(OFFER_OUTLASTS_DROP_BY);
                drop(offer);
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
        assert_eq!(source.own_folder, "1797896318.206528-54cc71");
        assert!(source.name.starts_with("Front Door School bus 19"));
        assert_eq!(
            source.name.len(),
            "Front Door School bus 1970-01-01 00-00-00.mp4".len()
        );
        assert!(!source.still_recording);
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
        assert!(source.still_recording);
        assert_eq!(review_source(&Value::Null, "", ""), None);
    }

    #[test]
    fn the_drag_has_the_files_url_and_a_portal_key_for_sandboxed_apps() {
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
