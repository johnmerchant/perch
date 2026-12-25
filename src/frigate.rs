use crate::model::{self, Review, ReviewUpdate, Severity, UpdateKind};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::fmt::Write as _;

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

    pub fn labels(&self) -> Vec<String> {
        let mut set: BTreeSet<&String> = self.0.objects.track.iter().collect();
        for c in self.0.cameras.values() {
            set.extend(&c.objects.track);
        }
        set.into_iter().cloned().collect()
    }

    pub fn zones(&self, camera: &str) -> Vec<String> {
        let on_every_camera = camera.is_empty();
        let mut set = BTreeSet::new();
        for (name, c) in &self.0.cameras {
            if on_every_camera || name == camera {
                set.extend(c.zones.keys().cloned());
            }
        }
        set.into_iter().collect()
    }

    pub fn genai_roles(&self) -> BTreeSet<String> {
        const EVERY_ROLE: [&str; 3] = ["descriptions", "chat", "embeddings"];
        let mut roles = BTreeSet::new();
        for p in self.0.genai_providers() {
            if p.provider.is_empty() {
                continue;
            }
            match p.roles {
                Some(r) => roles.extend(r),
                None => roles.extend(EVERY_ROLE.map(str::to_owned)),
            }
        }
        roles
    }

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

    pub fn chat_questions(&self) -> Vec<(String, String)> {
        const MOST_QUESTIONS: usize = 3;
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
            let not_asked_about = tracking.find(|c| asked.iter().all(|(_, a)| a != *c));
            if let Some(camera) = not_asked_about.or(first) {
                asked.push((label.to_owned(), camera.clone()));
            }
            if asked.len() == MOST_QUESTIONS {
                break;
            }
        }
        asked
    }

    pub fn semantic_search(&self) -> bool {
        self.0.semantic_search.enabled
    }

    pub fn face_recognition(&self) -> bool {
        self.0.face_recognition.enabled
    }

    pub fn plate_recognition(&self) -> bool {
        self.0.lpr.enabled
    }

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

    pub fn aspect(&self, camera: &str) -> f64 {
        self.camera(camera)
            .map(|c| &c.detect)
            .filter(|d| d.width > 0 && d.height > 0)
            .map_or(0.0, |d| f64::from(d.width) / f64::from(d.height))
    }

    pub fn detect_size(&self, camera: &str) -> String {
        self.camera(camera)
            .map(|c| &c.detect)
            .filter(|d| d.width > 0 && d.height > 0)
            .map_or_else(String::new, |d| format!("{}×{}", d.width, d.height))
    }

    pub fn detect_fps(&self, camera: &str) -> u32 {
        self.camera(camera).map_or(0, |c| c.detect.fps)
    }

    pub fn live_stream_for(&self, camera: &str, quality: &str, large: bool) -> String {
        let quality = match quality {
            "main" | "sub" => quality,
            _ if large => "main",
            _ => "sub",
        };
        self.live_stream(camera, quality)
    }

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

pub fn label_name(label: &str) -> String {
    let spaced = label.replace(['_', '-'], " ");
    let mut chars = spaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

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

macro_rules! icon_breeze_lacks {
    ($name:literal) => {
        concat!(
            "qrc:/qt/qml/dev/johnmerchant/perch/data/objects/",
            $name,
            ".svg"
        )
    };
}

pub fn label_icon(label: &str) -> &'static str {
    match label {
        "bicycle" => icon_breeze_lacks!("bicycle"),
        "motorcycle" => icon_breeze_lacks!("motorcycle"),
        "dog" => icon_breeze_lacks!("dog"),
        "cat" => icon_breeze_lacks!("cat"),
        "bird" => icon_breeze_lacks!("bird"),
        _ => theme_icon(label),
    }
}

pub fn theme_icon(label: &str) -> &'static str {
    match label {
        "person" => "im-user",
        "car" => "car",
        "dog" | "cat" | "bird" => "animal",
        "package" => "package",
        _ => "tag",
    }
}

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

const LENGTH_WHILE_IT_GOES_ON: f64 = -1.0;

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
        "length": review.end_time.map_or(LENGTH_WHILE_IT_GOES_ON, |end| (end - review.start_time).max(0.0)),
        "reviewed": review.has_been_reviewed,
        "threat": meta.potential_threat_level,
        "about": about,
    })
}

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

pub fn file_path(disk: &str) -> String {
    for dir in ["/clips/", "/exports/", "/recordings/"] {
        if let Some(i) = disk.find(dir) {
            return disk[i..].to_owned();
        }
    }
    disk.to_owned()
}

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
            let filters = !v.is_empty() && v != "all";
            filters.then(|| format!("{}={}", encode(k), encode(&v)))
        })
        .collect();
    if parts.is_empty() {
        String::new()
    } else {
        format!("?{}", parts.join("&"))
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "`as` saturates, and real timestamps are far inside the range"
)]
pub fn whole_secs(secs: f64) -> i64 {
    secs as i64
}

#[allow(
    clippy::cast_precision_loss,
    reason = "timestamps fit f64's 52-bit mantissa exactly"
)]
pub fn secs_f64(secs: i64) -> f64 {
    secs as f64
}

pub fn encode(s: &str) -> String {
    const KEPT_BY_ENCODE_URI_COMPONENT: &[u8] = b"-_.!~*'()";
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || KEPT_BY_ENCODE_URI_COMPONENT.contains(&b) {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

pub fn recording_paths(camera: &str, start: f64, end: f64) -> [String; 2] {
    let (s, e) = (whole_secs(start.floor()), whole_secs(end.ceil()));
    let hls = format!("/vod/{camera}/start/{s}/end/{e}/index.m3u8");
    let mp4_cut_on_demand = format!("/api/{camera}/start/{s}/end/{e}/clip.mp4");
    [hls, mp4_cut_on_demand]
}

pub fn state_key(feature: &str) -> &str {
    match feature {
        "recordings" => "record",
        f => f,
    }
}

#[derive(Debug, PartialEq)]
pub enum Event {
    AllCameras(Value),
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
    Review(Value),
    Stats(Value),
    Watch(Value),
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

pub fn unreviewed(summary: &Value) -> Option<(i64, i64)> {
    let d = model::from_value::<model::ReviewSummary>(summary).last_24_hours?;
    let alerts = (d.total_alert - d.reviewed_alert).max(0);
    let detections = (d.total_detection - d.reviewed_detection).max(0);
    Some((alerts, detections))
}

pub fn alerts_since(items: &[Review], since: f64) -> usize {
    let new =
        |r: &&Review| r.severity == Severity::Alert && !r.has_been_reviewed && r.start_time > since;
    items.iter().filter(new).count()
}

pub fn track_review(recent: &mut Vec<Value>, update: &Value) {
    const MOST_RECENT: usize = 30;
    let item = &update["after"];
    recent.retain(|r| r["id"] != item["id"]);
    recent.insert(0, item.clone());
    recent.truncate(MOST_RECENT);
}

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

pub fn unreviewed_ids(items: &[Review]) -> Vec<String> {
    items
        .iter()
        .filter(|i| !i.has_been_reviewed && !i.id.is_empty())
        .map(|i| i.id.clone())
        .collect()
}

pub fn next_review_start(reviews: &[Review], position: f64, direction: i32) -> Option<f64> {
    next_start(reviews.iter().map(|r| r.start_time), position, direction)
}

pub fn next_start(starts: impl Iterator<Item = f64>, position: f64, direction: i32) -> Option<f64> {
    const GRACE_AHEAD_SECONDS: f64 = 1.0;
    const GRACE_BEHIND_SECONDS: f64 = 6.0;
    if direction > 0 {
        starts
            .filter(|s| *s > position + GRACE_AHEAD_SECONDS)
            .min_by(f64::total_cmp)
    } else {
        starts
            .filter(|s| *s < position - GRACE_BEHIND_SECONDS)
            .max_by(f64::total_cmp)
    }
}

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

pub fn review_clip_path(r: &Review, now: f64) -> String {
    const SECONDS_EITHER_SIDE: f64 = 2.0;
    format!(
        "/api/{}/start/{}/end/{}/clip.mp4",
        r.camera,
        whole_secs((r.start_time - SECONDS_EITHER_SIDE).floor()),
        whole_secs((r.end_time.unwrap_or(now) + SECONDS_EITHER_SIDE).ceil())
    )
}

pub fn worth_notifying(u: &ReviewUpdate, alerts: bool, detections: bool, muted: &[String]) -> bool {
    let item = &u.after;
    let alert = item.severity == Severity::Alert;
    let became_an_alert = alert
        && u.before
            .as_ref()
            .is_some_and(|b| b.severity != Severity::Alert);
    let fresh = u.kind == UpdateKind::New || became_an_alert;
    fresh && (if alert { alerts } else { detections }) && !muted.contains(&item.camera)
}

pub fn sub_label(event: &Value) -> String {
    match &event["sub_label"] {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.first().and_then(Value::as_str).unwrap_or("").to_owned(),
        _ => String::new(),
    }
}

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

pub fn event_duration(event: &Value) -> f64 {
    match (event["start_time"].as_f64(), event["end_time"].as_f64()) {
        (Some(s), Some(e)) if e >= s => e - s,
        _ => LENGTH_WHILE_IT_GOES_ON,
    }
}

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

pub fn items(list: &Value) -> Vec<Value> {
    list.as_array().cloned().unwrap_or_default()
}

pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

pub fn sort_by(items: &mut [Value], key: &str, descending: bool) {
    items.sort_by(|a, b| {
        let (a, b) = (&a[key], &b[key]);
        let order = match (a.as_f64(), b.as_f64()) {
            (Some(x), Some(y)) => x.total_cmp(&y),
            _ => a.to_string().cmp(&b.to_string()),
        };
        let order = if descending { order.reverse() } else { order };
        let missing_last = a.is_null().cmp(&b.is_null());
        missing_last.then(order)
    });
}

pub fn muted(list: &str) -> Vec<String> {
    list.split(',')
        .filter(|c| !c.is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn with_muted(list: &str, camera: &str, on: bool) -> String {
    let mut cams: Vec<String> = muted(list).into_iter().filter(|c| c != camera).collect();
    if on {
        cams.push(camera.to_owned());
    }
    cams.join(",")
}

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
    }

    #[test]
    fn a_review_going_on_with_only_motion_has_no_length_yet() {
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
    fn the_overview_groups_by_label_in_frigates_order() {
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
    fn a_camera_turned_off_at_runtime_is_still_listed() {
        let c = cfg(json!({"cameras": {
            "yard": {"enabled": false, "enabled_in_config": true},
        }}));
        assert_eq!(c.cameras(), ["yard"]);
    }

    #[test]
    fn labels_and_zones() {
        assert_eq!(config().labels(), ["dog", "person"]);
        assert_eq!(config().zones(""), ["lawn", "path", "step"]);
        assert_eq!(config().zones("yard"), ["lawn", "path"]);
        assert_eq!(config().zones("nowhere"), [] as [std::string::String; 0]);
    }

    #[test]
    fn a_genai_provider_without_roles_has_them_all() {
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
        assert_eq!(pairs(&Config::default()), Vec::new());
    }

    #[test]
    fn a_lone_camera_is_asked_about_more_than_once() {
        let pair = |l: &str, c: &str| (l.to_owned(), c.to_owned());
        let one = cfg(json!({"cameras": {"drive": {"objects": {
            "track": ["cat", "car", "person", "bird"]}}}}));
        assert_eq!(
            one.chat_questions(),
            [
                pair("person", "drive"),
                pair("car", "drive"),
                pair("cat", "drive")
            ]
        );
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
    }

    #[test]
    fn the_aspect_is_what_frigate_detects_at_as_a_sub_stream_may_be_squashed() {
        let c = config();
        assert!((c.aspect("front_door") - 16.0 / 9.0).abs() < 1e-9);
        assert!(c.aspect("yard").abs() < 1e-9);
        assert_eq!(c.detect_size("yard"), "");
        assert_eq!(c.detect_fps("yard"), 0);
    }

    #[test]
    fn auto_is_the_sub_stream_unless_large_and_the_other_is_tried_next() {
        let c = config();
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
    fn a_review_clip_is_cut_from_recordings_as_only_that_endpoint_seeks() {
        let r = json!({"id": "1", "camera": "yard", "start_time": 10.2});
        assert_eq!(
            review_clip_path(&rv(&r), 20.0),
            "/api/yard/start/8/end/22/clip.mp4"
        );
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
    }

    #[test]
    fn the_next_review_is_never_the_one_playing_now() {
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
