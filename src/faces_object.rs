//! `FaceLibrary`: Frigate's face library (the People page). The people
//! Frigate knows, each with their face images and when and where they were
//! last seen; the faces it saw but could not name ("train"); and the changes
//! an administrator can make: name a face, add a person or an image, rename,
//! move and delete.
//!
//! Frigate keeps the library as folders of images (`/api/faces`, served
//! under `/clips/faces/`). Everything here but the list needs an admin
//! account; for others Frigate answers 403, which is said plainly.

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module, so the crate's
// `unsafe_code = "deny"` is lifted for this file only. The generated code
// also compares the f64 property for changes.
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
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// The people, by name: {name, image (a path on Frigate, or ""),
        /// count (images), lastSeen (Unix seconds, or 0), camera (where)}.
        #[qproperty(QVariant, people)]
        /// Their names.
        #[qproperty(QStringList, names)]
        /// Faces Frigate saw but did not name, newest first: {file, image,
        /// guess (the closest name, or ""), score (0 to 1), time, event}.
        #[qproperty(QVariant, unknown)]
        /// The library is being fetched.
        #[qproperty(bool, loading)]
        /// It has been, at least once.
        #[qproperty(bool, loaded)]
        /// Frigate would not show it to this account (not an admin).
        #[qproperty(bool, forbidden)]
        /// The account may change it.
        #[qproperty(bool, admin)]
        /// A change is on its way.
        #[qproperty(bool, busy)]
        /// Frigate's version (`FrigateClient.version`): moving one image to
        /// another person needs 0.18.
        #[qproperty(QString, version, READ, WRITE = set_version, NOTIFY)]
        #[qproperty(bool, can_move, cxx_name = "canMove")]
        /// Why the last fetch failed, or "".
        #[qproperty(QString, error)]
        /// The last change worked; `message` says so, or why not.
        #[qproperty(bool, succeeded)]
        #[qproperty(QString, message)]
        /// One person whose images to keep in `personImages`, or "".
        #[qproperty(QString, person, READ, WRITE = set_person, NOTIFY)]
        /// `person`'s images, newest first: {file, image}.
        #[qproperty(QVariant, person_images, cxx_name = "personImages")]
        /// When and where `person` was last seen: Unix seconds (0 if
        /// never) and the camera.
        #[qproperty(f64, person_seen, cxx_name = "personSeen")]
        #[qproperty(QString, person_camera, cxx_name = "personCamera")]
        type FaceLibrary = super::FaceLibraryRust;

        #[cxx_name = "setVersion"]
        fn set_version(self: Pin<&mut Self>, version: QString);

        #[cxx_name = "setPerson"]
        fn set_person(self: Pin<&mut Self>, person: QString);

        /// Fetch the library again.
        #[qinvokable]
        fn refresh(self: Pin<&mut Self>);

        /// A person's images, newest first: {file, image}.
        #[qinvokable]
        fn images(&self, name: &QString) -> QVariant;

        /// Name an unknown face: it becomes one of `name`'s images.
        #[qinvokable]
        fn assign(self: Pin<&mut Self>, file: &QString, name: &QString);

        /// Add a person, with no images yet.
        #[qinvokable]
        fn create(self: Pin<&mut Self>, name: &QString);

        /// Add an image to `name` from a local file (a file:// URL or path).
        #[qinvokable]
        fn upload(self: Pin<&mut Self>, name: &QString, file: &QString);

        /// Delete some of `name`'s images ("train" for unknown faces).
        #[qinvokable]
        fn remove(self: Pin<&mut Self>, name: &QString, files: &QStringList);

        /// Delete a person and all their images.
        #[qinvokable]
        #[cxx_name = "removePerson"]
        fn remove_person(self: Pin<&mut Self>, name: &QString);

        #[qinvokable]
        fn rename(self: Pin<&mut Self>, name: &QString, new_name: &QString);

        /// Move one of `name`'s images to `new_name`.
        #[qinvokable]
        #[cxx_name = "moveImage"]
        fn move_image(self: Pin<&mut Self>, name: &QString, file: &QString, new_name: &QString);

        /// A change was made (and the library is fetched again), or not:
        /// see `succeeded` and `message`.
        #[qsignal]
        fn done(self: Pin<&mut Self>);
    }

    impl cxx_qt::Threading for FaceLibrary {}
}

use crate::client_object::{http, http_json, success};
use crate::frigate::{self, encode};
use crate::session;
use crate::variant::{string_list, to_variant};
use core::fmt::Write as _;
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QStringList, QVariant};
use serde_json::{json, Map, Value};

/// The folder Frigate keeps unnamed faces in.
const TRAIN: &str = "train";
/// Unknown faces shown at most.
const UNKNOWN_SHOWN: usize = 200;

#[derive(Default)]
pub struct FaceLibraryRust {
    people: QVariant,
    names: QStringList,
    unknown: QVariant,
    loading: bool,
    loaded: bool,
    forbidden: bool,
    admin: bool,
    busy: bool,
    version: QString,
    can_move: bool,
    error: QString,
    succeeded: bool,
    message: QString,
    person: QString,
    person_images: QVariant,
    person_seen: f64,
    person_camera: QString,
    /// When and where each person was last seen.
    seen: std::collections::BTreeMap<String, (f64, String)>,
    /// `/api/faces` as it last came.
    faces: Map<String, Value>,
    /// Bumped by each fetch, so only the latest one's answer is kept.
    fetch: u64,
}

/// A path on Frigate for one image in the library.
pub fn image_path(name: &str, file: &str) -> String {
    format!("/clips/faces/{}/{}", encode(name), encode(file))
}

/// The time an image was added, from its name (`<name>-<unix time>.webp`,
/// as Frigate saves them); 0 when it has none.
fn image_time(file: &str) -> f64 {
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    stem.rsplit_once('-')
        .and_then(|(_, t)| t.parse::<f64>().ok())
        .filter(|t| t.is_finite())
        .unwrap_or(0.0)
}

/// A person's image files, newest first.
pub fn person_images(faces: &Map<String, Value>, name: &str) -> Vec<String> {
    let mut files: Vec<String> = faces
        .get(name)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    files.sort_by(|a, b| {
        image_time(b)
            .total_cmp(&image_time(a))
            .then_with(|| a.cmp(b))
    });
    files
}

/// The people in `/api/faces`, by name, without the unknown faces.
pub fn names(faces: &Map<String, Value>) -> Vec<String> {
    let mut names: Vec<String> = faces.keys().filter(|k| *k != TRAIN).cloned().collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// An unknown face from its file name, as Frigate names them:
/// `<event id>-<unix time>-<closest name>-<score>.webp`, where the event id
/// is itself `<time>-<random>`.
pub fn unknown_face(file: &str) -> Value {
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let parts: Vec<&str> = stem.split('-').collect();
    let (event, time, guess, score) = match parts.as_slice() {
        [a, b, t, rest @ .., s] if !rest.is_empty() => (
            format!("{a}-{b}"),
            t.parse::<f64>().unwrap_or(0.0),
            rest.join("-"),
            s.parse::<f64>().unwrap_or(0.0),
        ),
        _ => (String::new(), 0.0, String::new(), 0.0),
    };
    let guess = if guess == "unknown" {
        String::new()
    } else {
        guess
    };
    json!({
        "file": file, "image": image_path(TRAIN, file), "guess": guess,
        "score": if score.is_finite() { score } else { 0.0 },
        "time": if time.is_finite() { time } else { 0.0 }, "event": event,
    })
}

/// The unknown faces, newest first, at most `UNKNOWN_SHOWN`.
pub fn unknown_faces(faces: &Map<String, Value>) -> Vec<Value> {
    let mut list: Vec<Value> = faces
        .get(TRAIN)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(unknown_face)
        .collect();
    list.sort_by(|a, b| {
        let t = |v: &Value| v["time"].as_f64().unwrap_or(0.0);
        t(b).total_cmp(&t(a))
    });
    list.truncate(UNKNOWN_SHOWN);
    list
}

/// When and where a person was last seen: the newest tracked object with
/// their sub-label, from `/api/events?sub_labels=<name>&limit=1`.
pub fn last_seen(events: &Value) -> (f64, String) {
    events
        .as_array()
        .and_then(|a| a.first())
        .map_or((0.0, String::new()), |e| {
            (
                e["start_time"].as_f64().unwrap_or(0.0),
                e["camera"].as_str().unwrap_or("").to_owned(),
            )
        })
}

/// A person as the page shows them.
pub fn person(faces: &Map<String, Value>, name: &str, seen: &(f64, String)) -> Value {
    let images = person_images(faces, name);
    json!({
        "name": name,
        "image": images.first().map(|f| image_path(name, f)).unwrap_or_default(),
        "count": images.len(),
        "lastSeen": seen.0, "camera": seen.1,
    })
}

/// Frigate's version is at least `major.minor`.
pub fn at_least(version: &str, major: u64, minor: u64) -> bool {
    let mut parts = version
        .trim()
        .trim_start_matches('v')
        .split(['.', '-'])
        .map(|p| p.parse::<u64>().ok());
    match (parts.next().flatten(), parts.next().flatten()) {
        (Some(a), Some(b)) => (a, b) >= (major, minor),
        _ => false,
    }
}

/// A name as Frigate takes it: trimmed, and not empty or a path.
pub fn clean_name(name: &str) -> Option<String> {
    let name = name.trim();
    (!name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\']))
        .then(|| name.to_owned())
}

/// What to say when a change failed.
pub fn failure(status: i32, text: &str) -> String {
    match status {
        0 => text.to_owned(),
        401 | 403 => "Only a Frigate administrator can change the face library.".to_owned(),
        _ => match frigate::error_message(text) {
            m if m.is_empty() => format!("Frigate answered HTTP {status}."),
            m => m,
        },
    }
}

/// A multipart form with one file, as Frigate's upload takes it: the body
/// and its content type.
pub fn multipart(file_name: &str, data: &[u8], boundary: &str) -> (Vec<u8>, String) {
    let safe: String = file_name
        .chars()
        .filter(|c| !matches!(c, '"' | '\r' | '\n' | '\\'))
        .collect();
    let kind = match safe.rsplit_once('.').map(|(_, e)| e.to_lowercase()) {
        Some(e) if e == "png" => "image/png",
        Some(e) if e == "webp" => "image/webp",
        _ => "image/jpeg",
    };
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{safe}\"\r\n\
         Content-Type: {kind}\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(data);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (body, format!("multipart/form-data; boundary={boundary}"))
}

/// Upload a local file to `name`'s images.
fn register(name: &str, local: &str) -> (i32, String) {
    let local = local.strip_prefix("file://").unwrap_or(local);
    let local = crate::proxy::percent_decode(local);
    let data = match std::fs::read(&local) {
        Ok(d) => d,
        Err(e) => return (0, format!("Could not read {local}: {e}")),
    };
    let file_name = std::path::Path::new(&local).file_name().map_or_else(
        || "face.jpg".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    let mut nonce = [0u8; 12];
    let _ = getrandom::fill(&mut nonce);
    let boundary = nonce.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    });
    let (body, kind) = multipart(&file_name, &data, &format!("perch{boundary}"));
    let Some(s) = session::current() else {
        return (0, "Not connected.".to_owned());
    };
    let path = format!("/api/faces/{}/register", encode(name));
    match s.send("POST", &path, Some(&body), &[("content-type", &kind)]) {
        Ok(mut r) => (
            i32::from(r.status().as_u16()),
            r.body_mut().read_to_string().unwrap_or_default(),
        ),
        Err(e) => (0, e.to_string()),
    }
}

/// Everything a fetch brings back.
struct Fetched {
    status: i32,
    text: String,
    faces: Map<String, Value>,
    admin: bool,
    people: Vec<Value>,
    seen: std::collections::BTreeMap<String, (f64, String)>,
}

fn fetch() -> Fetched {
    let (_, profile) = http("GET", "/api/profile", None);
    let admin = serde_json::from_str::<Value>(&profile)
        .ok()
        .is_none_or(|p| p["role"].as_str().is_none_or(|r| r == "admin"));
    let (status, text) = http("GET", "/api/faces", None);
    let faces = match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(m)) if success(status) => m,
        _ => Map::new(),
    };
    let mut seen = std::collections::BTreeMap::new();
    let mut people = Vec::new();
    for n in names(&faces) {
        let path = format!(
            "/api/events{}",
            frigate::query(&json!({"sub_labels": n, "limit": 1, "include_thumbnails": 0}))
        );
        let (status, text) = http("GET", &path, None);
        let last = if success(status) {
            last_seen(&serde_json::from_str(&text).unwrap_or(Value::Null))
        } else {
            (0.0, String::new())
        };
        people.push(person(&faces, &n, &last));
        seen.insert(n, last);
    }
    Fetched {
        status,
        text,
        faces,
        admin,
        people,
        seen,
    }
}

impl qobject::FaceLibrary {
    pub fn set_version(mut self: Pin<&mut Self>, version: QString) {
        if self.rust().version == version {
            return;
        }
        let can_move = at_least(&version.to_string(), 0, 18);
        self.as_mut().rust_mut().version = version;
        self.as_mut().version_changed();
        self.as_mut().set_can_move(can_move);
    }

    pub fn set_person(mut self: Pin<&mut Self>, person: QString) {
        if self.rust().person == person {
            return;
        }
        self.as_mut().rust_mut().person = person;
        self.as_mut().person_changed();
        self.update_person_images();
    }

    fn update_person_images(mut self: Pin<&mut Self>) {
        let person = self.rust().person.clone();
        let images = self.images(&person);
        let (seen, camera) = self
            .rust()
            .seen
            .get(&person.to_string())
            .cloned()
            .unwrap_or_default();
        self.as_mut().set_person_images(images);
        self.as_mut().set_person_seen(seen);
        self.as_mut()
            .set_person_camera(QString::from(camera.as_str()));
    }

    pub fn refresh(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().fetch += 1;
        let id = self.rust().fetch;
        self.as_mut().set_loading(true);
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let f = fetch();
            let _ = qt_thread.queue(move |mut this| {
                if this.rust().fetch != id {
                    return;
                }
                let ok = success(f.status);
                let forbidden = f.status == 401 || f.status == 403;
                let error = if ok || forbidden {
                    String::new()
                } else {
                    failure(f.status, &f.text)
                };
                let names = names(&f.faces);
                let unknown = Value::Array(unknown_faces(&f.faces));
                this.as_mut().rust_mut().faces = f.faces;
                this.as_mut().rust_mut().seen = f.seen;
                this.as_mut().update_person_images();
                this.as_mut().set_admin(f.admin && !forbidden);
                this.as_mut().set_forbidden(forbidden);
                this.as_mut().set_error(QString::from(error.as_str()));
                this.as_mut().set_names(string_list(names));
                this.as_mut().set_unknown(to_variant(&unknown));
                this.as_mut()
                    .set_people(to_variant(&Value::Array(f.people)));
                this.as_mut().set_loaded(true);
                this.as_mut().set_loading(false);
            });
        });
    }

    pub fn images(&self, name: &QString) -> QVariant {
        let name = name.to_string();
        let list: Vec<Value> = person_images(&self.rust().faces, &name)
            .into_iter()
            .map(|f| json!({"image": image_path(&name, &f), "file": f}))
            .collect();
        to_variant(&Value::Array(list))
    }

    /// Send a change on a background thread; `changed` says how it went,
    /// and the library is fetched again after one that worked.
    fn change(
        mut self: Pin<&mut Self>,
        done: &'static str,
        send: impl FnOnce() -> (i32, String) + Send + 'static,
    ) {
        self.as_mut().set_busy(true);
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let (status, text) = send();
            let ok = success(status);
            let message = if ok {
                done.to_owned()
            } else {
                failure(status, &text)
            };
            let _ = qt_thread.queue(move |mut this| {
                this.as_mut().set_busy(false);
                this.as_mut().set_succeeded(ok);
                this.as_mut().set_message(QString::from(message.as_str()));
                this.as_mut().done();
                if ok {
                    this.refresh();
                }
            });
        });
    }

    /// Say a change was refused before it was sent.
    fn refuse(mut self: Pin<&mut Self>, message: &str) {
        self.as_mut().set_succeeded(false);
        self.as_mut().set_message(QString::from(message));
        self.as_mut().done();
    }

    pub fn assign(self: Pin<&mut Self>, file: &QString, name: &QString) {
        let Some(name) = clean_name(&name.to_string()) else {
            return self.refuse("Give the person a name.");
        };
        let path = format!("/api/faces/train/{}/classify", encode(&name));
        let body = json!({"training_file": file.to_string()});
        self.change("Face named.", move || http_json("POST", &path, &body));
    }

    pub fn create(self: Pin<&mut Self>, name: &QString) {
        let Some(name) = clean_name(&name.to_string()) else {
            return self.refuse("Give the person a name.");
        };
        let path = format!("/api/faces/{}/create", encode(&name));
        self.change("Person added.", move || http("POST", &path, None));
    }

    pub fn upload(self: Pin<&mut Self>, name: &QString, file: &QString) {
        let (name, file) = (name.to_string(), file.to_string());
        self.change("Image added.", move || register(&name, &file));
    }

    pub fn remove(self: Pin<&mut Self>, name: &QString, files: &QStringList) {
        let path = format!("/api/faces/{}/delete", encode(&name.to_string()));
        let ids: Vec<String> = files.iter().map(ToString::to_string).collect();
        let body = json!({ "ids": ids });
        self.change("Deleted.", move || http_json("POST", &path, &body));
    }

    pub fn remove_person(self: Pin<&mut Self>, name: &QString) {
        let name = name.to_string();
        let ids = person_images(&self.rust().faces, &name);
        let path = format!("/api/faces/{}/delete", encode(&name));
        let body = json!({ "ids": ids });
        self.change("Person deleted.", move || http_json("POST", &path, &body));
    }

    pub fn rename(self: Pin<&mut Self>, name: &QString, new_name: &QString) {
        let Some(new_name) = clean_name(&new_name.to_string()) else {
            return self.refuse("Give the person a name.");
        };
        let path = format!("/api/faces/{}/rename", encode(&name.to_string()));
        let body = json!({ "new_name": new_name });
        self.change("Renamed.", move || http_json("PUT", &path, &body));
    }

    pub fn move_image(self: Pin<&mut Self>, name: &QString, file: &QString, new_name: &QString) {
        let Some(new_name) = clean_name(&new_name.to_string()) else {
            return self.refuse("Give the person a name.");
        };
        let path = format!("/api/faces/{}/reclassify", encode(&name.to_string()));
        let body = json!({"id": file.to_string(), "new_name": new_name});
        self.change("Image moved.", move || http_json("POST", &path, &body));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> Map<String, Value> {
        match json!({
            "bob": ["bob-1700000000.5.webp", "bob-1800000000.0.webp", "odd.png"],
            "Alice": [],
            "train": [
                "1700000000.1-abc123-1700000001.5-bob-0.71.webp",
                "1800000000.1-def456-1800000001.5-unknown-0.2.webp",
                "garbage.webp"
            ]
        }) {
            Value::Object(m) => m,
            _ => unreachable!(),
        }
    }

    #[test]
    fn people_and_images() {
        let f = library();
        assert_eq!(names(&f), ["Alice", "bob"]);
        assert_eq!(
            person_images(&f, "bob"),
            ["bob-1800000000.0.webp", "bob-1700000000.5.webp", "odd.png"]
        );
        let p = person(&f, "bob", &(5.0, "yard".into()));
        assert_eq!(p["image"], "/clips/faces/bob/bob-1800000000.0.webp");
        assert_eq!(p["count"], 3);
        assert_eq!(p["lastSeen"], 5.0);
        let empty = person(&f, "Alice", &(0.0, String::new()));
        assert_eq!(empty["image"], "");
        assert_eq!(
            image_path("Anne Marie", "a b.webp"),
            "/clips/faces/Anne%20Marie/a%20b.webp"
        );
    }

    #[test]
    fn unknown_faces_parse_their_names() {
        let u = unknown_faces(&library());
        assert_eq!(u.len(), 3);
        assert_eq!(u[0]["event"], "1800000000.1-def456");
        assert_eq!(u[0]["guess"], "");
        assert_eq!(u[1]["guess"], "bob");
        assert_eq!(u[1]["score"], 0.71);
        assert_eq!(u[1]["time"], 1_700_000_001.5);
        assert_eq!(
            u[1]["image"],
            "/clips/faces/train/1700000000.1-abc123-1700000001.5-bob-0.71.webp"
        );
        assert_eq!(u[2]["file"], "garbage.webp");
        assert_eq!(u[2]["time"], 0.0);
        // A name with a dash in it.
        assert_eq!(
            unknown_face("1.1-a-2.0-Anne-Marie-0.9.webp")["guess"],
            "Anne-Marie"
        );
    }

    #[test]
    fn last_seen_from_events() {
        assert_eq!(
            last_seen(&json!([{"start_time": 12.5, "camera": "yard"}])),
            (12.5, "yard".into())
        );
        assert_eq!(last_seen(&json!([])), (0.0, String::new()));
        assert_eq!(last_seen(&json!({"success": false})), (0.0, String::new()));
    }

    #[test]
    fn versions_and_failures() {
        assert!(at_least("0.18.4", 0, 18));
        assert!(at_least("0.19.0-beta1", 0, 18));
        assert!(at_least("1.0.0", 0, 18));
        assert!(!at_least("0.17.0-mock", 0, 18));
        assert!(!at_least("", 0, 18));
        assert!(failure(403, "").contains("administrator"));
        assert_eq!(
            failure(400, r#"{"message": "Invalid name: x"}"#),
            "Invalid name: x"
        );
        assert_eq!(failure(500, ""), "Frigate answered HTTP 500.");
        assert_eq!(failure(0, "Not connected."), "Not connected.");
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("  Anne Marie "), Some("Anne Marie".into()));
        assert_eq!(clean_name("   "), None);
        assert_eq!(clean_name(""), None);
        assert_eq!(clean_name(".."), None);
        assert_eq!(clean_name("a/b"), None);
    }

    #[test]
    fn uploads_are_multipart() {
        let (body, kind) = multipart("me\".PNG", b"\x89PNG", "b0");
        assert_eq!(kind, "multipart/form-data; boundary=b0");
        let text = String::from_utf8_lossy(&body);
        assert!(text.starts_with(
            "--b0\r\nContent-Disposition: form-data; name=\"file\"; filename=\"me.PNG\"\r\n"
        ));
        assert!(text.contains("Content-Type: image/png\r\n\r\n\u{FFFD}PNG\r\n--b0--\r\n"));
    }
}
