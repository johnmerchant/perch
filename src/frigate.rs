//! What Perch makes of Frigate's config and event socket: the cameras to
//! show, labels, zones, generative AI roles, stream and file paths, live
//! camera state. Frigate's data is typed in `model`, leniently, since its
//! fields vary between versions; lists QML passes in stay JSON.

use crate::model::{self, Review, ReviewUpdate, Severity, UpdateKind};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// Frigate's `/api/config`, typed (see `model::Config`).
#[derive(Default)]
pub struct Config(model::Config);

impl Config {
    pub fn parse(text: &str) -> Config {
        Config(
            serde_json::from_str::<Value>(text)
                .map(|v| model::from_value(&v))
                .unwrap_or_default(),
        )
    }

    fn camera(&self, name: &str) -> Option<&model::Camera> {
        self.0.cameras.get(name)
    }

    pub fn has_camera(&self, name: &str) -> bool {
        self.camera(name).is_some()
    }

    /// Camera names in the order Frigate's UI shows them: without those
    /// disabled in the config (`enabled_in_config: false`) or hidden from
    /// the dashboard, by `ui.order`, then by name. A camera turned off at
    /// runtime keeps `enabled_in_config` and stays.
    pub fn cameras(&self) -> Vec<String> {
        let mut names: Vec<(&String, i64)> = self
            .0
            .cameras
            .iter()
            .filter(|(_, c)| c.enabled_in_config != Some(false))
            .filter(|(_, c)| c.ui.dashboard != Some(false))
            .map(|(n, c)| (n, c.ui.order))
            .collect();
        names.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(b.0)));
        names.into_iter().map(|(n, _)| n.clone()).collect()
    }

    /// Labels any camera tracks, sorted.
    pub fn labels(&self) -> Vec<String> {
        let mut set: BTreeSet<&String> = self.0.objects.track.iter().collect();
        for c in self.0.cameras.values() {
            set.extend(&c.objects.track);
        }
        set.into_iter().cloned().collect()
    }

    /// Zone names on `camera`, or on every camera when it is "".
    pub fn zones(&self, camera: &str) -> Vec<String> {
        let mut set = BTreeSet::new();
        for (name, c) in &self.0.cameras {
            if camera.is_empty() || name == camera {
                set.extend(c.zones.keys().cloned());
            }
        }
        set.into_iter().collect()
    }

    /// The roles Frigate's `GenAI` providers have: "chat", "descriptions",
    /// "embeddings". A provider without `roles` has all three.
    pub fn genai_roles(&self) -> BTreeSet<String> {
        let mut roles = BTreeSet::new();
        for p in self.0.genai_providers() {
            if p.provider.is_empty() {
                continue;
            }
            match p.roles {
                Some(r) => roles.extend(r),
                None => roles.extend(["descriptions", "chat", "embeddings"].map(str::to_owned)),
            }
        }
        roles
    }

    /// The provider that answers in Ask and its model ("claude · haiku"),
    /// or "".
    pub fn chat_model(&self) -> String {
        let chats = |p: &model::GenAiProvider| {
            !p.provider.is_empty()
                && p.roles
                    .as_ref()
                    .is_none_or(|r| r.iter().any(|r| r == "chat"))
        };
        let Some(p) = self.0.genai_providers().into_iter().find(chats) else {
            return String::new();
        };
        let name = if p.name.is_empty() {
            p.provider
        } else {
            p.name
        };
        if p.model.is_empty() {
            name
        } else {
            format!("{name} · {}", p.model)
        }
    }

    /// What to ask about first: up to three labels, each on a camera that
    /// tracks it, a different camera each while there are enough.
    pub fn chat_questions(&self) -> Vec<(String, String)> {
        let cameras = self.cameras();
        let mut asked: Vec<(String, String)> = Vec::new();
        for label in ["person", "car", "dog", "cat", "package", "bird"] {
            let mut tracking = cameras.iter().filter(|name| {
                let own = self.camera(name).map(|c| &c.objects.track);
                let track = own.filter(|t| !t.is_empty());
                track
                    .unwrap_or(&self.0.objects.track)
                    .iter()
                    .any(|l| l == label)
            });
            let first = tracking.clone().next();
            let new = tracking.find(|c| asked.iter().all(|(_, a)| a != *c));
            if let Some(camera) = new.or(first) {
                asked.push((label.to_owned(), camera.clone()));
            }
            if asked.len() == 3 {
                break;
            }
        }
        asked
    }

    pub fn semantic_search(&self) -> bool {
        self.0.semantic_search.enabled
    }

    /// Frigate recognises faces (`face_recognition.enabled`).
    pub fn face_recognition(&self) -> bool {
        self.0.face_recognition.enabled
    }

    /// Frigate reads license plates (`lpr.enabled`).
    pub fn plate_recognition(&self) -> bool {
        self.0.lpr.enabled
    }

    /// The camera's friendly name, or its name with `_` and `-` as spaces
    /// and each word capitalised.
    pub fn camera_name(&self, camera: &str) -> String {
        match self.camera(camera).and_then(|c| c.friendly_name.as_deref()) {
            Some(n) if !n.is_empty() => n.to_owned(),
            _ => title_words(camera),
        }
    }

    pub fn has_ptz(&self, camera: &str) -> bool {
        self.camera(camera)
            .is_some_and(|c| !c.onvif.host.is_empty())
    }

    /// The picture's shape, width over height, or 0 when Frigate doesn't
    /// say. A camera's sub-stream may be squashed (a wide picture sent as
    /// 704x576), so it is drawn in this shape instead of its own.
    pub fn aspect(&self, camera: &str) -> f64 {
        self.camera(camera)
            .map(|c| &c.detect)
            .filter(|d| d.width > 0 && d.height > 0)
            .map_or(0.0, |d| f64::from(d.width) / f64::from(d.height))
    }

    /// The size Frigate detects at, as shown, or "".
    pub fn detect_size(&self, camera: &str) -> String {
        self.camera(camera)
            .map(|c| &c.detect)
            .filter(|d| d.width > 0 && d.height > 0)
            .map_or_else(String::new, |d| format!("{}×{}", d.width, d.height))
    }

    /// The frames a second Frigate is set to look at, or 0.
    pub fn detect_fps(&self, camera: &str) -> u32 {
        self.camera(camera).map_or(0, |c| c.detect.fps)
    }

    /// The go2rtc stream to watch at `quality` ("auto", "main" or "sub"):
    /// "auto" is the sub-stream where the picture is small (a grid tile,
    /// the tray) and the main stream where it is `large`.
    pub fn live_stream_for(&self, camera: &str, quality: &str, large: bool) -> String {
        let quality = match quality {
            "main" | "sub" => quality,
            _ if large => "main",
            _ => "sub",
        };
        self.live_stream(camera, quality)
    }

    /// The streams to try, in order: the one `live_stream_for` picks, then
    /// the camera's other (sub or main), so a stream that fails to open
    /// falls back to one that may not.
    pub fn live_streams_for(&self, camera: &str, quality: &str, large: bool) -> Vec<String> {
        let first = self.live_stream_for(camera, quality, large);
        let other = if first == self.live_stream(camera, "main") {
            self.live_stream(camera, "sub")
        } else {
            self.live_stream(camera, "main")
        };
        if other == first {
            vec![first]
        } else {
            vec![first, other]
        }
    }

    /// The go2rtc stream to watch: the first of the camera's live streams
    /// in the config (the main one), or the last for "sub"; the camera's
    /// name when it lists none.
    pub fn live_stream(&self, camera: &str, quality: &str) -> String {
        let streams: Vec<&str> = self
            .camera(camera)
            .map(|c| c.live.streams.values().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let pick = if quality == "sub" {
            streams.last()
        } else {
            streams.first()
        };
        pick.map_or_else(|| camera.to_owned(), |s| (*s).to_owned())
    }
}

/// `front_door` as "Front Door".
pub fn title_words(name: &str) -> String {
    let spaced = name.replace(['_', '-'], " ");
    let mut out = String::with_capacity(spaced.len());
    let mut start = true;
    for c in spaced.chars() {
        if start && c.is_alphanumeric() {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
        start = !(c.is_alphanumeric() || c == '_');
    }
    out
}

/// A label as shown: `_` and `-` as spaces, first letter capitalised.
pub fn label_name(label: &str) -> String {
    let spaced = label.replace(['_', '-'], " ");
    let mut chars = spaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The objects and sounds in a review item, as shown, without repeats;
/// "" when there are none (motion only).
pub fn labels_text(item: &Review) -> String {
    let mut seen = Vec::<String>::new();
    for l in item.data.objects.iter().chain(&item.data.audio) {
        let name = label_name(&l.replace("-verified", ""));
        if !seen.contains(&name) {
            seen.push(name);
        }
    }
    seen.join(", ")
}

/// Where Perch's own icons of objects are, which build.rs puts there.
macro_rules! own_icon {
    ($name:literal) => {
        concat!(
            "qrc:/qt/qml/dev/johnmerchant/perch/data/objects/",
            $name,
            ".svg"
        )
    };
}

/// An object's icon: from the desktop's theme, or Perch's own of what
/// Breeze has no icon of.
pub fn label_icon(label: &str) -> &'static str {
    match label {
        "bicycle" => own_icon!("bicycle"),
        "motorcycle" => own_icon!("motorcycle"),
        "dog" => own_icon!("dog"),
        "cat" => own_icon!("cat"),
        "bird" => own_icon!("bird"),
        _ => theme_icon(label),
    }
}

/// The nearest in the desktop's theme, for programs that can't have Perch's.
pub fn theme_icon(label: &str) -> &'static str {
    match label {
        "person" => "im-user",
        "car" => "car",
        "dog" | "cat" | "bird" => "animal",
        "package" => "package",
        _ => "tag",
    }
}

/// The icons for a review item's objects and sounds, without repeats.
fn label_icons(item: &Review) -> Vec<&'static str> {
    let mut icons = Vec::new();
    for l in item.data.objects.iter().chain(&item.data.audio) {
        let icon = label_icon(&l.replace("-verified", ""));
        if !icons.contains(&icon) {
            icons.push(icon);
        }
    }
    icons
}

/// A review item as a `ListModel` row for its tile: the item itself, its
/// thumbnail's path, `icons` (comma-separated), when it started, how long it
/// was (-1 while it goes on), whether it was reviewed, Frigate's threat level
/// (0 normal, 1 suspicious, 2 threat), and `about`: a line each for its title
/// (or objects, or `motion`), the summary, and the camera and zones.
pub fn review_row(config: &Config, item: &Value, motion: &str) -> Value {
    let review: Review = model::from_value(item);
    let meta = review.data.metadata.clone().unwrap_or_default();
    let objects = labels_text(&review);
    let title = [meta.title.as_str(), objects.as_str(), motion]
        .into_iter()
        .find(|t| !t.is_empty())
        .unwrap_or_default()
        .to_owned();
    let place = std::iter::once(config.camera_name(&review.camera))
        .chain(review.data.zones.iter().map(|z| label_name(z)))
        .collect::<Vec<_>>()
        .join(" · ");
    let about = [title, meta.short_summary, place]
        .into_iter()
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    serde_json::json!({
        "item": item,
        "thumb": file_path(item["thumb_path"].as_str().unwrap_or_default()),
        "icons": label_icons(&review).join(","),
        "start": review.start_time,
        "length": review.end_time.map_or(-1.0, |end| (end - review.start_time).max(0.0)),
        "reviewed": review.has_been_reviewed,
        "threat": meta.potential_threat_level,
        "about": about,
    })
}

/// `/api/events/explore`'s answer (the latest tracked objects of every label,
/// each with its label's `event_count`) as `ListModel` rows, one per label in
/// Frigate's order: {label, name, count, events: [{eventId, camera, start,
/// about, hasClip, hasSnapshot}]}.
pub fn label_rows(config: &Config, events: &Value) -> Vec<Value> {
    let mut rows: Vec<(String, i64, Vec<Value>)> = Vec::new();
    for e in items(events) {
        let (Some(id), Some(label)) = (e["id"].as_str(), e["label"].as_str()) else {
            continue;
        };
        let camera = e["camera"].as_str().unwrap_or_default();
        let about = [
            label_name(label),
            sub_label(&e),
            plate(&e),
            config.camera_name(camera),
        ]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        let event = serde_json::json!({
            "eventId": id, "camera": camera, "about": about,
            "start": e["start_time"].as_f64().unwrap_or(0.0),
            "hasClip": truthy(&e["has_clip"]), "hasSnapshot": truthy(&e["has_snapshot"]),
        });
        match rows.iter_mut().find(|(l, ..)| l == label) {
            Some((_, _, events)) => events.push(event),
            None => rows.push((
                label.to_owned(),
                e["event_count"].as_i64().unwrap_or(0),
                vec![event],
            )),
        }
    }
    rows.into_iter()
        .map(|(label, count, events)| {
            serde_json::json!({
                "label": label, "name": label_name(&label), "count": count, "events": events,
            })
        })
        .collect()
}

/// A file path from the API (`thumb_path`, `video_path`:
/// /media/frigate/... or /var/lib/frigate/...) as a URL path on the server.
pub fn file_path(disk: &str) -> String {
    for dir in ["/clips/", "/exports/", "/recordings/"] {
        if let Some(i) = disk.find(dir) {
            return disk[i..].to_owned();
        }
    }
    disk.to_owned()
}

/// A query string from `params`, without empty values and "all".
pub fn query(params: &Value) -> String {
    let parts: Vec<String> = params
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| {
            let v = match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => b.to_string(),
                _ => return None,
            };
            (!v.is_empty() && v != "all").then(|| format!("{}={}", encode(k), encode(&v)))
        })
        .collect();
    if parts.is_empty() {
        String::new()
    } else {
        format!("?{}", parts.join("&"))
    }
}

/// Percent-encoding as JavaScript's encodeURIComponent.
/// Whole seconds, for a timestamp in seconds (already floored or ceiled).
/// `as` saturates and maps NaN to 0; real timestamps are far inside the
/// range either way.
#[allow(clippy::cast_possible_truncation)]
pub fn whole_secs(secs: f64) -> i64 {
    secs as i64
}

/// Seconds as f64, as QML takes them. Timestamps fit f64's 52-bit
/// mantissa exactly until long after anyone needs Perch.
#[allow(clippy::cast_precision_loss)]
pub fn secs_f64(secs: i64) -> f64 {
    secs as f64
}

pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Sources for recorded video between two times, best first: HLS from the
/// VOD module, then an MP4 Frigate cuts on demand. Paths on the server.
pub fn recording_paths(camera: &str, start: f64, end: f64) -> [String; 2] {
    let (s, e) = (whole_secs(start.floor()), whole_secs(end.ceil()));
    [
        format!("/vod/{camera}/start/{s}/end/{e}/index.m3u8"),
        format!("/api/{camera}/start/{s}/end/{e}/clip.mp4"),
    ]
}

/// The `camera_activity` key a feature's state is kept under.
pub fn state_key(feature: &str) -> &str {
    match feature {
        "recordings" => "record",
        f => f,
    }
}

/// What a message on the event socket means.
#[derive(Debug, PartialEq)]
pub enum Event {
    /// Every camera's state at once (`camera_activity`).
    AllCameras(Value),
    /// One camera's feature turned on or off.
    Feature {
        camera: String,
        key: &'static str,
        on: bool,
    },
    Motion {
        camera: String,
        on: bool,
    },
    ObjectCount {
        camera: String,
        count: i64,
    },
    /// A review segment started, changed or ended: {type, before, after}.
    Review(Value),
    Stats(Value),
    /// A VLM watch saw what it was asked to look for.
    Watch(Value),
    /// A tracked object's generative AI description changed.
    Description(Value),
    Ignored,
}

const STATE_TOPICS: [(&str, &str); 10] = [
    ("detect/state", "detect"),
    ("recordings/state", "record"),
    ("snapshots/state", "snapshots"),
    ("audio/state", "audio"),
    ("enabled/state", "enabled"),
    ("motion/state", "motion_detection"),
    ("notifications/state", "notifications"),
    ("review_alerts/state", "alerts"),
    ("review_detections/state", "detections"),
    ("ptz_autotracker/state", "autotracking"),
];

pub fn event(config: &Config, topic: &str, payload: &str) -> Event {
    let json = || serde_json::from_str::<Value>(payload).ok();
    match topic {
        "camera_activity" => json().map_or(Event::Ignored, Event::AllCameras),
        "reviews" => json()
            .filter(|u| u["after"]["id"].is_string())
            .map_or(Event::Ignored, Event::Review),
        "stats" => json().map_or(Event::Ignored, Event::Stats),
        "camera_monitoring" => json().map_or(Event::Ignored, Event::Watch),
        "tracked_object_update" => json()
            .filter(|u| u["type"] == "description" && u["id"].is_string())
            .map_or(Event::Ignored, Event::Description),
        _ => {
            let Some((camera, rest)) = topic.split_once('/') else {
                return Event::Ignored;
            };
            if !config.has_camera(camera) {
                return Event::Ignored;
            }
            let camera = camera.to_owned();
            let on = payload == "ON";
            if rest == "motion" {
                Event::Motion { camera, on }
            } else if rest == "all" {
                Event::ObjectCount {
                    camera,
                    count: payload.trim().parse().unwrap_or(0),
                }
            } else if let Some((_, key)) = STATE_TOPICS.iter().find(|(t, _)| *t == rest) {
                Event::Feature { camera, key, on }
            } else {
                Event::Ignored
            }
        }
    }
}

/// Every camera's live state: per camera {config: {detect, record, ...},
/// motion, objects: [...], objectCount}.
#[derive(Default)]
pub struct CameraState(pub Map<String, Value>);

impl CameraState {
    fn entry(&mut self, camera: &str) -> &mut Map<String, Value> {
        let e = self
            .0
            .entry(camera.to_owned())
            .or_insert_with(|| serde_json::json!({"config": {}, "motion": false, "objects": []}));
        if !e.is_object() {
            *e = serde_json::json!({});
        }
        e.as_object_mut()
            .unwrap_or_else(|| unreachable!("made an object just above"))
    }

    pub fn set_feature(&mut self, camera: &str, key: &str, on: bool) {
        let e = self.entry(camera);
        let config = e
            .entry("config")
            .or_insert_with(|| Value::Object(Map::new()));
        if !config.is_object() {
            *config = Value::Object(Map::new());
        }
        config[key] = Value::Bool(on);
    }

    #[cfg(test)]
    pub fn feature(&self, camera: &str, key: &str) -> bool {
        self.0
            .get(camera)
            .and_then(|c| c["config"][key].as_bool())
            .unwrap_or(false)
    }

    /// Apply an event; true if the state changed.
    pub fn apply(&mut self, event: &Event) -> bool {
        match event {
            Event::AllCameras(Value::Object(all)) => self.0.clone_from(all),
            Event::Feature { camera, key, on } => self.set_feature(camera, key, *on),
            Event::Motion { camera, on } => {
                self.entry(camera).insert("motion".into(), Value::Bool(*on));
            }
            Event::ObjectCount { camera, count } => {
                self.entry(camera)
                    .insert("objectCount".into(), Value::from(*count));
            }
            _ => return false,
        }
        true
    }
}

/// Unreviewed alerts and detections in the last 24 hours, from
/// `/api/review/summary`.
pub fn unreviewed(summary: &Value) -> Option<(i64, i64)> {
    let d = model::from_value::<model::ReviewSummary>(summary).last_24_hours?;
    Some((
        (d.total_alert - d.reviewed_alert).max(0),
        (d.total_detection - d.reviewed_detection).max(0),
    ))
}

/// How many of `items` are alerts to review that began after `since`.
pub fn alerts_since(items: &[Review], since: f64) -> usize {
    let new =
        |r: &&Review| r.severity == Severity::Alert && !r.has_been_reviewed && r.start_time > since;
    items.iter().filter(new).count()
}

/// The latest review segments seen on the event socket, newest first: the
/// update's `after`, replacing an older copy, at most 30.
pub fn track_review(recent: &mut Vec<Value>, update: &Value) {
    let item = &update["after"];
    recent.retain(|r| r["id"] != item["id"]);
    recent.insert(0, item.clone());
    recent.truncate(30);
}

/// A review item is in a list filtered by severity, camera, label and zone
/// ("" for any).
pub fn review_matches(
    item: &Review,
    severity: Severity,
    camera: &str,
    label: &str,
    zone: &str,
) -> bool {
    let has = |list: &[String], want: &str| want.is_empty() || list.iter().any(|s| s == want);
    item.severity == severity
        && (camera.is_empty() || item.camera == camera)
        && has(&item.data.objects, label)
        && has(&item.data.zones, zone)
}

/// The ids of the review items not yet reviewed.
pub fn unreviewed_ids(items: &[Review]) -> Vec<String> {
    items
        .iter()
        .filter(|i| !i.has_been_reviewed && !i.id.is_empty())
        .map(|i| i.id.clone())
        .collect()
}

/// The start of the next review item after `position` (direction > 0), or
/// of the one before it, leaving a few seconds' grace either way so the
/// item playing now is not picked again.
pub fn next_review_start(reviews: &[Review], position: f64, direction: i32) -> Option<f64> {
    next_start(reviews.iter().map(|r| r.start_time), position, direction)
}

/// The same among any items' `starts`.
pub fn next_start(starts: impl Iterator<Item = f64>, position: f64, direction: i32) -> Option<f64> {
    if direction > 0 {
        starts
            .filter(|s| *s > position + 1.0)
            .min_by(f64::total_cmp)
    } else {
        starts
            .filter(|s| *s < position - 6.0)
            .max_by(f64::total_cmp)
    }
}

/// A review item as the tray applet shows it (its times are added in
/// QML, in the user's locale): `title` is the camera's name, `motion` what
/// to call an item with no objects, `thumb` a local file URL, `clip` a URL
/// for the item's span of recording.
pub fn tray_item(r: &Review, title: &str, motion: &str, thumb: &str, clip: &str) -> Value {
    let meta = r.data.metadata.clone().unwrap_or_default();
    let labels = if meta.title.is_empty() {
        match labels_text(r) {
            l if l.is_empty() => motion.to_owned(),
            l => l,
        }
    } else {
        meta.title
    };
    let severity = match r.severity {
        Severity::Alert => "alert",
        Severity::Detection => "detection",
        Severity::Other => "",
    };
    json!({
        "id": r.id, "camera": r.camera, "cameraTitle": title,
        "labels": labels,
        "summary": meta.short_summary,
        "threat": meta.potential_threat_level,
        "start": r.start_time, "end": r.end_time.unwrap_or(0.0),
        "severity": severity, "reviewed": r.has_been_reviewed,
        "thumb": thumb, "clip": clip,
    })
}

/// The path of a review item's span of recording, a couple of seconds
/// either side: that endpoint supports range requests, which the player
/// needs to seek; /api/review/<id>/clip.mp4 does not.
pub fn review_clip_path(r: &Review, now: f64) -> String {
    format!(
        "/api/{}/start/{}/end/{}/clip.mp4",
        r.camera,
        whole_secs((r.start_time - 2.0).floor()),
        whole_secs((r.end_time.unwrap_or(now) + 2.0).ceil())
    )
}

/// A review update deserves a notification: a new segment, or a detection
/// that became an alert, of a kind the user wants, from a camera not muted.
pub fn worth_notifying(u: &ReviewUpdate, alerts: bool, detections: bool, muted: &[String]) -> bool {
    let item = &u.after;
    let alert = item.severity == Severity::Alert;
    let fresh = u.kind == UpdateKind::New
        || (alert
            && u.before
                .as_ref()
                .is_some_and(|b| b.severity != Severity::Alert));
    fresh && (if alert { alerts } else { detections }) && !muted.contains(&item.camera)
}

/// A tracked object's sub-label: Frigate sends a name, or [name, score].
pub fn sub_label(event: &Value) -> String {
    match &event["sub_label"] {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.first().and_then(Value::as_str).unwrap_or("").to_owned(),
        _ => String::new(),
    }
}

/// A tracked object's recognised license plate, or "": `data.recognized_license_plate`
/// in Frigate's lists, or the top-level field some versions send.
pub fn plate(event: &Value) -> String {
    [
        &event["data"]["recognized_license_plate"],
        &event["recognized_license_plate"],
    ]
    .into_iter()
    .find_map(|v| match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_owned()),
        Value::Array(a) => a.first().and_then(Value::as_str).map(str::to_owned),
        _ => None,
    })
    .unwrap_or_default()
}

/// A tracked object's best score (0 to 1): `data.top_score`, else its
/// `top_score`, else `data.score`; 0 if it has none.
pub fn event_score(event: &Value) -> f64 {
    [
        &event["data"]["top_score"],
        &event["top_score"],
        &event["data"]["score"],
        &event["score"],
    ]
    .into_iter()
    .find_map(Value::as_f64)
    .filter(|s| s.is_finite() && *s > 0.0)
    .unwrap_or(0.0)
}

/// How long a tracked object was followed, in seconds; -1 while it still is.
pub fn event_duration(event: &Value) -> f64 {
    match (event["start_time"].as_f64(), event["end_time"].as_f64()) {
        (Some(s), Some(e)) if e >= s => e - s,
        _ => -1.0,
    }
}

/// A list of things to show as text: strings as they are, objects by their
/// description or text, anything else as JSON.
pub fn texts(list: &Value) -> Vec<String> {
    items(list)
        .iter()
        .map(|v| match v {
            Value::String(s) => s.clone(),
            v => v["description"]
                .as_str()
                .or_else(|| v["text"].as_str())
                .map_or_else(|| v.to_string(), str::to_owned),
        })
        .collect()
}

/// The items of an array; none for anything else.
pub fn items(list: &Value) -> Vec<Value> {
    list.as_array().cloned().unwrap_or_default()
}

/// JavaScript's idea of true: not false, 0, "", null or missing.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// Sort objects by a field: numbers by value, anything else as text;
/// those without it last.
pub fn sort_by(items: &mut [Value], key: &str, descending: bool) {
    items.sort_by(|a, b| {
        let (a, b) = (&a[key], &b[key]);
        let order = match (a.as_f64(), b.as_f64()) {
            (Some(x), Some(y)) => x.total_cmp(&y),
            _ => a.to_string().cmp(&b.to_string()),
        };
        let order = if descending { order.reverse() } else { order };
        a.is_null().cmp(&b.is_null()).then(order)
    });
}

/// The cameras in a comma-separated list (the muted-cameras setting).
pub fn muted(list: &str) -> Vec<String> {
    list.split(',')
        .filter(|c| !c.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `list` with `camera` in it or not.
pub fn with_muted(list: &str, camera: &str, on: bool) -> String {
    let mut cams: Vec<String> = muted(list).into_iter().filter(|c| c != camera).collect();
    if on {
        cams.push(camera.to_owned());
    }
    cams.join(",")
}

/// The message in an error answer from Frigate: its `message` or `detail`,
/// else the text itself.
pub fn error_message(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            ["message", "detail"]
                .iter()
                .find_map(|k| v[*k].as_str().map(str::to_owned))
        })
        .unwrap_or_else(|| body.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cfg(v: Value) -> Config {
        Config(model::from_value(&v))
    }
    fn rv(v: &Value) -> Review {
        model::from_value(v)
    }
    fn upd(v: &Value) -> ReviewUpdate {
        model::from_value(v)
    }

    fn config() -> Config {
        cfg(json!({
            "objects": {"track": ["person"]},
            "genai": {"ollama": {"provider": "ollama", "roles": ["descriptions"]},
                      "off": {"provider": ""}},
            "semantic_search": {"enabled": true},
            "cameras": {
                "yard": {"ui": {"order": 2}, "objects": {"track": ["dog", "person"]},
                         "zones": {"lawn": {}, "path": {}}},
                "front_door": {"friendly_name": "", "ui": {"order": 1},
                               "live": {"streams": {"Main": "front_main", "Sub": "front_sub"}},
                               "onvif": {"host": "10.0.0.2"}, "zones": {"step": {}},
                               "detect": {"width": 1280, "height": 720}},
                "attic": {"ui": {"order": 1}},
                "hidden": {"ui": {"dashboard": false}},
                "off": {"enabled_in_config": false},
                "broken": "not an object"
            }
        }))
    }

    #[test]
    fn a_review_tile_says_what_where_and_how_long() {
        let item = json!({
            "id": "r1", "camera": "front_door", "start_time": 100.0, "end_time": 142.5,
            "severity": "alert", "has_been_reviewed": true,
            "thumb_path": "/media/frigate/clips/review/thumb-r1.webp",
            "data": {"objects": ["person", "person-verified", "car"], "zones": ["path"],
                     "metadata": {"title": "Delivery", "shortSummary": "A parcel.",
                                  "potential_threat_level": 1}},
        });
        let row = review_row(&config(), &item, "Motion");
        assert_eq!(row["about"], "Delivery\nA parcel.\nFront Door · Path");
        assert_eq!(row["icons"], "im-user,car");
        assert_eq!(row["thumb"], "/clips/review/thumb-r1.webp");
        assert_eq!(row["length"], 42.5);
        assert_eq!(row["threat"], 1.0);
        assert_eq!(row["reviewed"], true);
        assert_eq!(row["item"], item);
        // Still going, and nothing but motion.
        let row = review_row(&config(), &json!({"camera": "yard"}), "Motion");
        assert_eq!(row["about"], "Motion\nYard");
        assert_eq!(row["length"], -1.0);
        assert_eq!(row["icons"], "");
    }

    #[test]
    fn perchs_own_icons_are_built_in() {
        let build = include_str!("../build.rs");
        for label in ["bicycle", "motorcycle", "dog", "cat", "bird"] {
            let (_, file) = label_icon(label).split_once("/perch/").unwrap();
            assert!(build.contains(file), "{file} is not in build.rs");
        }
        assert_eq!(label_icon("car"), theme_icon("car"));
    }

    #[test]
    fn the_overview_groups_by_label() {
        let events = json!([
            {"id": "a", "label": "person", "camera": "front_door", "start_time": 5.0,
             "sub_label": "Alex", "event_count": 778},
            {"id": "b", "label": "person", "camera": "yard", "start_time": 4.0, "event_count": 778},
            {"id": "c", "label": "dog", "camera": "yard", "start_time": 9.0, "event_count": 1},
            {"label": "no id"}, 7,
        ]);
        let rows = label_rows(&config(), &events);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["name"], "Person");
        assert_eq!(rows[0]["count"], 778);
        assert_eq!(rows[0]["events"][0]["about"], "Person · Alex · Front Door");
        assert_eq!(rows[0]["events"][1]["eventId"], "b");
        assert_eq!(rows[1]["label"], "dog");
        assert_eq!(
            label_rows(&config(), &json!("nonsense")),
            Vec::<Value>::new()
        );
    }

    #[test]
    fn cameras_by_order_then_name_without_hidden_or_disabled() {
        assert_eq!(
            config().cameras(),
            ["broken", "attic", "front_door", "yard"]
        );
        assert_eq!(
            Config::parse("not json").cameras(),
            [] as [std::string::String; 0]
        );
        assert_eq!(
            Config::parse(r#"{"cameras": []}"#).cameras(),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn labels_and_zones() {
        assert_eq!(config().labels(), ["dog", "person"]);
        assert_eq!(config().zones(""), ["lawn", "path", "step"]);
        assert_eq!(config().zones("yard"), ["lawn", "path"]);
        assert_eq!(config().zones("nowhere"), [] as [std::string::String; 0]);
    }

    #[test]
    fn genai_roles_from_one_provider_or_many() {
        let roles = config().genai_roles();
        assert_eq!(roles.into_iter().collect::<Vec<_>>(), ["descriptions"]);
        let one = cfg(json!({"genai": {"provider": "openai"}}));
        assert_eq!(one.genai_roles().len(), 3);
        assert!(cfg(json!({"genai": {"provider": ""}}))
            .genai_roles()
            .is_empty());
        assert!(Config::default().genai_roles().is_empty());
        assert!(config().semantic_search());
    }

    #[test]
    fn who_answers_in_ask() {
        assert_eq!(config().chat_model(), "");
        assert_eq!(Config::default().chat_model(), "");
        let one = cfg(json!({"genai": {"provider": "openai"}}));
        assert_eq!(one.chat_model(), "openai");
        let many = cfg(json!({"genai": {
            "a": {"provider": "ollama", "model": "llava", "roles": ["descriptions"]},
            "claude": {"provider": "openai", "model": "haiku", "roles": ["chat"]},
        }}));
        assert_eq!(many.chat_model(), "claude · haiku");
    }

    #[test]
    fn first_questions_are_about_what_is_tracked() {
        let pairs = |c: &Config| c.chat_questions();
        let pair = |l: &str, c: &str| (l.to_owned(), c.to_owned());
        assert_eq!(
            pairs(&config()),
            [pair("person", "broken"), pair("dog", "yard")]
        );
        // One camera is asked about more than once.
        let one = cfg(json!({"cameras": {"drive": {"objects": {
            "track": ["cat", "car", "person", "bird"]}}}}));
        assert_eq!(
            pairs(&one),
            [
                pair("person", "drive"),
                pair("car", "drive"),
                pair("cat", "drive")
            ]
        );
        assert_eq!(pairs(&Config::default()), Vec::new());
    }

    #[test]
    fn names_and_streams() {
        let c = config();
        assert_eq!(c.camera_name("front_door"), "Front Door");
        assert_eq!(c.camera_name("back-yard_2"), "Back Yard 2");
        assert_eq!(label_name("license_plate"), "License plate");
        assert_eq!(label_name(""), "");
        assert!(c.has_ptz("front_door") && !c.has_ptz("yard"));
        assert_eq!(c.live_stream("front_door", "main"), "front_main");
        assert_eq!(c.live_stream("front_door", "sub"), "front_sub");
        assert_eq!(c.live_stream("yard", "sub"), "yard");
        assert!((c.aspect("front_door") - 16.0 / 9.0).abs() < 1e-9);
        assert!(c.aspect("yard").abs() < 1e-9);
        assert_eq!(c.detect_size("yard"), "");
        assert_eq!(c.detect_fps("yard"), 0);
        assert_eq!(c.live_stream_for("front_door", "auto", false), "front_sub");
        assert_eq!(c.live_stream_for("front_door", "auto", true), "front_main");
        assert_eq!(c.live_stream_for("front_door", "main", false), "front_main");
        assert_eq!(c.live_stream_for("front_door", "sub", true), "front_sub");
        assert_eq!(c.live_stream_for("yard", "auto", true), "yard");
        assert_eq!(
            c.live_streams_for("front_door", "auto", false),
            ["front_sub", "front_main"]
        );
        assert_eq!(
            c.live_streams_for("front_door", "auto", true),
            ["front_main", "front_sub"]
        );
        assert_eq!(c.live_streams_for("yard", "auto", false), ["yard"]);
    }

    #[test]
    fn review_labels() {
        let item = json!({"data": {"objects": ["person", "person-verified", "car"],
                                   "audio": ["dog_bark"]}});
        assert_eq!(labels_text(&rv(&item)), "Person, Car, Dog bark");
        assert_eq!(labels_text(&rv(&json!({}))), "");
    }

    #[test]
    fn paths_and_queries() {
        assert_eq!(file_path("/media/frigate/clips/a.jpg"), "/clips/a.jpg");
        assert_eq!(file_path("/somewhere/else"), "/somewhere/else");
        let q = query(&json!({"camera": "all", "label": "a b", "limit": 5, "x": "", "y": null}));
        assert_eq!(q, "?label=a%20b&limit=5");
        assert_eq!(query(&json!({})), "");
        assert_eq!(
            recording_paths("yard", 10.5, 20.2),
            [
                "/vod/yard/start/10/end/21/index.m3u8",
                "/api/yard/start/10/end/21/clip.mp4"
            ]
        );
    }

    #[test]
    fn events_update_camera_state() {
        let c = config();
        let mut s = CameraState::default();
        let e = event(&c, "yard/detect/state", "ON");
        assert!(s.apply(&e));
        assert!(s.feature("yard", "detect"));
        assert!(s.apply(&event(&c, "yard/recordings/state", "OFF")));
        assert!(!s.feature("yard", "record"));
        assert!(s.apply(&event(&c, "yard/motion", "ON")));
        assert_eq!(s.0["yard"]["motion"], true);
        assert!(s.apply(&event(&c, "yard/all", "3")));
        assert_eq!(s.0["yard"]["objectCount"], 3);
        assert_eq!(event(&c, "nowhere/motion", "ON"), Event::Ignored);
        assert_eq!(event(&c, "yard/unknown", "ON"), Event::Ignored);
        assert_eq!(event(&c, "reviews", "{bad"), Event::Ignored);
        let all = event(
            &c,
            "camera_activity",
            r#"{"yard": {"config": {"detect": true}}}"#,
        );
        assert!(s.apply(&all));
        assert!(s.feature("yard", "detect") && !s.0.contains_key("attic"));
        let d = event(
            &c,
            "tracked_object_update",
            r#"{"type": "description", "id": "1"}"#,
        );
        assert!(matches!(d, Event::Description(_)));
    }

    #[test]
    fn plates_scores_and_durations() {
        assert_eq!(
            plate(&json!({"data": {"recognized_license_plate": " AB123 "}})),
            "AB123"
        );
        assert_eq!(
            plate(&json!({"recognized_license_plate": ["XY9", 0.9]})),
            "XY9"
        );
        assert_eq!(
            plate(&json!({"data": {"recognized_license_plate": null}})),
            ""
        );
        assert_eq!(
            plate(&json!({"data": {"recognized_license_plate": ""}})),
            ""
        );
        assert!(
            (event_score(&json!({"data": {"top_score": 0.8}, "top_score": 0.5})) - 0.8).abs()
                < 1e-9
        );
        assert!(
            (event_score(&json!({"top_score": null, "data": {"score": 0.6}})) - 0.6).abs() < 1e-9
        );
        assert!(event_score(&json!({})).abs() < 1e-9);
        assert!(
            (event_duration(&json!({"start_time": 10.0, "end_time": 12.5})) - 2.5).abs() < 1e-9
        );
        assert!(
            (event_duration(&json!({"start_time": 10.0, "end_time": null})) + 1.0).abs() < 1e-9
        );
    }

    #[test]
    fn sub_labels_and_texts() {
        assert_eq!(sub_label(&json!({"sub_label": "Bob"})), "Bob");
        assert_eq!(sub_label(&json!({"sub_label": ["Bob", 0.9]})), "Bob");
        assert_eq!(sub_label(&json!({"sub_label": null})), "");
        let t = texts(&json!(["a", {"description": "b"}, {"text": "c"}, {"x": 1}]));
        assert_eq!(t, ["a", "b", "c", "{\"x\":1}"]);
        assert_eq!(texts(&json!("not a list")), [] as [std::string::String; 0]);
    }

    #[test]
    fn tray_items_and_notifications() {
        let r = json!({"id": "1", "camera": "yard", "start_time": 10.2, "severity": "alert",
                       "data": {"objects": ["dog"], "metadata": {"title": "", "shortSummary": "A dog"}}});
        let t = tray_item(&rv(&r), "Yard", "Motion", "file:///t.jpg", "http://c");
        assert_eq!(t["labels"], "Dog");
        assert_eq!(t["summary"], "A dog");
        assert_eq!(t["reviewed"], false);
        assert_eq!(
            tray_item(&rv(&json!({})), "", "Motion", "", "")["labels"],
            "Motion"
        );
        assert_eq!(
            review_clip_path(&rv(&r), 20.0),
            "/api/yard/start/8/end/22/clip.mp4"
        );
        let new = json!({"type": "new", "after": r});
        assert!(worth_notifying(&upd(&new), true, false, &[]));
        assert!(!worth_notifying(&upd(&new), false, true, &[]));
        assert!(!worth_notifying(
            &upd(&new),
            true,
            true,
            &["yard".to_owned()]
        ));
        let promoted = json!({"type": "update", "before": {"severity": "detection"}, "after": r});
        assert!(worth_notifying(&upd(&promoted), true, false, &[]));
        let update = json!({"type": "update", "before": {"severity": "alert"}, "after": r});
        assert!(!worth_notifying(&upd(&update), true, true, &[]));
    }

    #[test]
    fn summaries_and_recent_reviews() {
        let s = json!({"last24Hours": {"total_alert": 5, "reviewed_alert": 2,
                                        "total_detection": 1, "reviewed_detection": 3}});
        assert_eq!(unreviewed(&s), Some((3, 0)));
        assert_eq!(unreviewed(&json!({})), None);
        let items = json!([
            {"id": "1", "severity": "alert", "start_time": 20.0},
            {"id": "2", "severity": "alert", "start_time": 10.0},
            {"id": "3", "severity": "alert", "start_time": 20.0, "has_been_reviewed": true},
            {"id": "4", "severity": "detection", "start_time": 20.0},
        ]);
        assert_eq!(alerts_since(&model::reviews(&items), 15.0), 1);
        let mut recent = vec![json!({"id": "a"}), json!({"id": "b"})];
        track_review(&mut recent, &json!({"after": {"id": "b", "n": 2}}));
        assert_eq!(recent, [json!({"id": "b", "n": 2}), json!({"id": "a"})]);
        assert_eq!(error_message(r#"{"message": "No"}"#), "No");
        assert_eq!(error_message(" plain "), "plain");
        assert_eq!(with_muted("a,,b", "c", true), "a,b,c");
        assert_eq!(with_muted("a,b", "a", false), "b");
        assert_eq!(muted(""), Vec::<String>::new());
        let mut l = vec![json!({"d": 1}), json!({"d": 3}), json!({})];
        sort_by(&mut l, "d", true);
        assert_eq!(l, [json!({"d": 3}), json!({"d": 1}), json!({})]);
        assert!(truthy(&json!(1)) && !truthy(&json!("")) && !truthy(&json!(null)));
        let r = json!({"id": "1", "severity": "alert", "camera": "yard",
                       "data": {"objects": ["dog"], "zones": ["lawn"]}});
        assert!(review_matches(&rv(&r), Severity::Alert, "", "", ""));
        assert!(review_matches(
            &rv(&r),
            Severity::Alert,
            "yard",
            "dog",
            "lawn"
        ));
        assert!(!review_matches(&rv(&r), Severity::Detection, "", "", ""));
        assert!(!review_matches(&rv(&r), Severity::Alert, "", "cat", ""));
        let list = json!([r, {"id": "2", "has_been_reviewed": true}, {"id": "3"}]);
        assert_eq!(unreviewed_ids(&model::reviews(&list)), ["1", "3"]);
        let rs = json!([{"start_time": 100.0}, {"start_time": 50.0}, {"start_time": 200.0}]);
        assert_eq!(
            next_review_start(&model::reviews(&rs), 100.0, 1),
            Some(200.0)
        );
        assert_eq!(
            next_review_start(&model::reviews(&rs), 100.0, -1),
            Some(50.0)
        );
        assert_eq!(
            next_review_start(&model::reviews(&rs), 104.0, -1),
            Some(50.0)
        );
        assert_eq!(next_review_start(&model::reviews(&rs), 250.0, 1), None);
    }
}
