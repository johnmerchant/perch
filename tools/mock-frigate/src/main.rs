//! A stand-in Frigate for tests and screenshots: the HTTP API Perch uses, the
//! event WebSocket, and go2rtc's MSE WebSocket, over made-up cameras that
//! show test patterns. Nothing here is anyone's real data.
//!
//!   cargo run --manifest-path tools/mock-frigate/Cargo.toml -- [--port 5055] [--media DIR]
//!       [--require-header 'Name: value'] [--viewer] [--auth] [--visits]
//!
//! `--require-header` refuses (403) any request without that header, as a
//! proxy in front of Frigate that wants an access token would. `--viewer`
//! answers as Frigate does an account that is not an admin. `--auth` wants a
//! login, as Frigate's authenticated port does: everything but `/api/login`,
//! WebSockets included, answers 401 without the token it hands out.
//! `--visits` has people come and go, for the live pop-up.
//!
//! `POST /mock/<camera>/<fault>` makes a camera `offline`, `skipping` (every
//! frame), `frozen`, `black`, `covered`, `moved` or `infrared` (which is no
//! fault), and `ok` again; `POST /mock/server/<fault>` makes the server
//! answer with an `error` (502), want a login (`signin`), refuse the event
//! socket (`noevents`), serve old stats (`stuck`), or have just started
//! (`restarted`), and `ok` again. To have it gone, stop it.
//!
//! The media (colour-bar video, HLS recordings, snapshots) is made with
//! ffmpeg into DIR on first run (`tools/mock-frigate-media.sh`). Times are
//! relative to when the mock starts, so "today" always has reviews.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines
)]

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The cameras: name, shown name, zones, what it tracks. Each shows its own
/// test pattern (tools/mock-frigate-media.sh).
const CAMERAS: &[(&str, &str, &[&str], &[&str])] = &[
    (
        "front_door",
        "Front Door",
        &["porch", "path"],
        &["person", "dog", "package"],
    ),
    (
        "driveway",
        "Driveway",
        &["drive", "street"],
        &["person", "car", "bicycle"],
    ),
    (
        "backyard",
        "Backyard",
        &["lawn", "deck"],
        &["person", "dog", "cat", "bird"],
    ),
];

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// A small deterministic generator, so the made-up day is the same each run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[(self.next() % items.len() as u64) as usize]
    }
    fn unit(&mut self) -> f64 {
        (self.next() % 10_000) as f64 / 10_000.0
    }
}

const SUMMARIES: &[(&str, &str)] = &[
    (
        "Delivery at the front door",
        "A courier leaves a parcel on the porch and walks back to the street.",
    ),
    (
        "Neighbour walking a dog",
        "A person walks a dog along the path without stopping.",
    ),
    (
        "Car arrives in the driveway",
        "A car pulls into the driveway and the driver goes inside.",
    ),
    (
        "Cat crosses the lawn",
        "A cat walks across the lawn and under the deck.",
    ),
    (
        "Cyclist passes the house",
        "A cyclist rides past on the street.",
    ),
];

struct State {
    started: f64,
    reviews: Vec<Value>,
    events: Vec<Value>,
    exports: Vec<Value>,
    /// Export cases, as `/api/cases` has them.
    cases: Vec<Value>,
    /// Motion searches: id to (camera, start, end, when it began, cancelled).
    searches: BTreeMap<String, (String, f64, f64, f64, bool)>,
    /// For new ids.
    serial: u64,
    /// The face library: a folder of images per person, and "train" for
    /// faces not yet named, as Frigate keeps it.
    faces: BTreeMap<String, Vec<String>>,
    /// Answer as Frigate does an account that is not an admin (--viewer).
    viewer: bool,
    media: PathBuf,
    /// What is wrong, by camera (or "server"): see the top of this file.
    faults: BTreeMap<String, String>,
    /// When Frigate started, and when its stats got stuck.
    up_since: f64,
    stuck_at: f64,
    /// The profile in use, or "".
    profile: String,
    /// Pictures served: each is another frame.
    frames: usize,
}

impl State {
    fn fault(&self, of: &str) -> &str {
        self.faults.get(of).map_or("ok", String::as_str)
    }

    /// `/mock/<of>/<fault>`.
    fn set_fault(&mut self, of: &str, fault: &str) {
        match (of, fault) {
            ("server", "restarted") => self.up_since = now(),
            ("server", "stuck") => self.stuck_at = now(),
            _ => {}
        }
        self.faults.insert(of.to_owned(), fault.to_owned());
    }

    /// A camera's latest picture, as it looks now, in `name`'s format.
    fn latest(&mut self, camera: &str, name: &str, height: Option<f64>) -> Reply {
        let small = height.is_some_and(|h| h <= 108.0);
        let kind = match self.fault(camera) {
            k @ ("black" | "covered" | "moved" | "infrared") => k,
            _ => "day",
        };
        let path = self.media.join(camera_in(camera));
        let path = match (kind, small) {
            ("day", false) if name.contains("webp") => path.join("latest.webp"),
            ("day", false) => path.join("latest.jpg"),
            (_, true) => path.join(format!("still/{kind}-small.jpg")),
            (_, false) => path.join(format!("still/{kind}.jpg")),
        };
        let Ok(mut picture) = std::fs::read(&path) else {
            return not_found();
        };
        // No two frames of a working camera make the same file: add a few
        // bytes after the picture's end, which no decoder minds.
        if self.fault(camera) != "frozen" {
            self.frames += 1;
            picture.extend(self.frames.to_be_bytes());
        }
        let webp = path.extension().is_some_and(|e| e == "webp");
        reply(200, if webp { "image/webp" } else { "image/jpeg" }, picture)
    }
}

/// Made-up people the face library knows, and plates the cars carry.
const PEOPLE: &[&str] = &["Alex", "Sam"];
const PLATES: &[&str] = &["ABC123", "XYZ789"];

fn build(started: f64, media: PathBuf, viewer: bool) -> State {
    let mut rng = Rng(0x00C0_10FB_A125);
    let mut reviews = Vec::new();
    let mut events = Vec::new();
    // About one review an hour per camera over the last day, a few of them
    // alerts with a generative AI summary.
    for i in 0..60u32 {
        let n = i as usize;
        let minutes_ago = 6 + i * 23 + (i * 7) % 11;
        let (camera, _, zones, labels) = CAMERAS[n % CAMERAS.len()];
        let start = started - f64::from(minutes_ago) * 60.0;
        let length = 8.0 + rng.unit() * 40.0;
        let label = rng.pick(labels);
        let alert = label == "person" || label == "car" || label == "package";
        let zone = rng.pick(zones);
        let event_id = format!("{start:.6}-{:06x}", rng.next() % 0xFF_FFFF);
        let review_id = format!("{start:.6}-r{:05x}", rng.next() % 0xF_FFFF);
        let (title, summary) = SUMMARIES[n % SUMMARIES.len()];
        let mut data = json!({
            "detections": [event_id], "objects": [label], "sub_labels": [],
            "zones": [zone], "audio": [],
        });
        if alert && n.is_multiple_of(2) {
            data["metadata"] = json!({
                "title": title, "shortSummary": summary, "scene": summary,
                "confidence": 0.9, "potential_threat_level": i64::from(n.is_multiple_of(7)),
            });
        }
        reviews.push(json!({
            "id": review_id, "camera": camera, "start_time": start,
            "end_time": if n == 0 { Value::Null } else { json!(start + length) },
            "severity": if alert { "alert" } else { "detection" },
            "has_been_reviewed": n > 4 && !n.is_multiple_of(3),
            "thumb_path": format!("/media/frigate/clips/review/thumb-{camera}-{review_id}.webp"),
            "data": data,
        }));
        let score = 0.7 + rng.unit() * 0.28;
        // Some people are recognised, and cars' plates read.
        let sub_label = match label {
            "person" if n % 3 != 2 => json!(PEOPLE[n % PEOPLE.len()]),
            _ => Value::Null,
        };
        let plate = (label == "car").then(|| PLATES[(n / 3) % PLATES.len()]);
        let path = path_for(&mut rng, n, label, start, length);
        events.push(json!({
            "id": event_id, "camera": camera, "label": label, "sub_label": sub_label,
            "start_time": start, "end_time": start + length,
            "top_score": score, "score": score, "false_positive": false,
            "has_clip": true, "has_snapshot": true, "retain_indefinitely": n == 3,
            "zones": [zone], "plus_id": null, "thumbnail": null,
            "data": {
                "type": "object", "score": score, "top_score": score,
                "box": [0.4, 0.3, 0.1, 0.3], "region": [0.3, 0.2, 0.4, 0.5],
                "description": if alert { summary } else { "" },
                "recognized_license_plate": plate,
                "recognized_license_plate_score": plate.map(|_| 0.93),
                "path_data": path,
            },
        }));
    }
    // A burst at the front door, close enough together that History's
    // timeline merges them into one card.
    for (k, (minutes_ago, label)) in [(20.0, "person"), (21.0, "package"), (22.5, "dog")]
        .into_iter()
        .enumerate()
    {
        let start = started - minutes_ago * 60.0;
        let review_id = format!("{start:.6}-b{k:04x}");
        reviews.push(json!({
            "id": review_id, "camera": "front_door", "start_time": start, "end_time": start + 25.0,
            "severity": if label == "dog" { "detection" } else { "alert" },
            "has_been_reviewed": true,
            "thumb_path": format!("/media/frigate/clips/review/thumb-front_door-{review_id}.webp"),
            "data": {"detections": [], "objects": [label], "sub_labels": [], "zones": ["porch"], "audio": []},
        }));
    }
    // Newest first, as Frigate gives them.
    reviews.sort_by(|a, b| {
        b["start_time"]
            .as_f64()
            .unwrap_or(0.0)
            .total_cmp(&a["start_time"].as_f64().unwrap_or(0.0))
    });
    let exports = vec![
        json!({"id": "driveway_export1", "camera": "driveway", "name": "Car arriving",
               "date": started - 7200.0, "in_progress": false,
               "video_path": "/media/frigate/exports/driveway_export1.mp4",
               "thumb_path": "/media/frigate/clips/export/driveway_export1.webp",
               "export_case": null}),
        json!({"id": "front_door_export1", "camera": "front_door", "name": "Parcel delivery",
               "date": started - 86_400.0, "in_progress": false,
               "video_path": "/media/frigate/exports/front_door_export1.mp4",
               "thumb_path": "/media/frigate/clips/export/front_door_export1.webp",
               "export_case": "deliveries01"}),
        json!({"id": "backyard_export1", "camera": "backyard", "name": "Fox on the lawn",
               "date": started - 30_000.0, "in_progress": false,
               "video_path": "/media/frigate/exports/backyard_export1.mp4",
               "thumb_path": "/media/frigate/clips/export/backyard_export1.webp",
               "export_case": "deliveries01"}),
    ];
    let mut faces = BTreeMap::new();
    for (i, name) in PEOPLE.iter().enumerate() {
        let images = (0..3 + i)
            .map(|k| format!("{name}-{:.1}.webp", started - 86_400.0 * (k as f64 + 1.0)))
            .collect();
        faces.insert((*name).to_owned(), images);
    }
    // Unnamed faces, named as Frigate names them:
    // <event id>-<time>-<closest name>-<score>.webp.
    let train = events
        .iter()
        .filter(|e| e["label"] == "person")
        .take(5)
        .enumerate()
        .map(|(i, e)| {
            let t = e["start_time"].as_f64().unwrap_or(started) + 1.0;
            let guess = if i % 2 == 0 {
                "unknown"
            } else {
                PEOPLE[i % PEOPLE.len()]
            };
            format!(
                "{}-{t:.1}-{guess}-0.{}.webp",
                e["id"].as_str().unwrap_or(""),
                41 + i * 9
            )
        })
        .collect();
    faces.insert("train".to_owned(), train);
    let cases = vec![json!({
        "id": "deliveries01", "name": "Deliveries", "description": null,
        "created_at": started - 90_000.0, "updated_at": started - 90_000.0,
    })];
    State {
        started,
        reviews,
        events,
        exports,
        cases,
        searches: BTreeMap::new(),
        serial: 0,
        faces,
        viewer,
        media,
        faults: BTreeMap::new(),
        up_since: started - 3.0 * 86_400.0,
        profile: String::new(),
        stuck_at: 0.0,
        frames: 0,
    }
}

/// Where a made-up object went, as Frigate records it in `data.path_data`:
/// `[[x, y], time]`, the bottom centre of its box as a fraction of the
/// frame, a point each time it has moved a little. Some objects stay put
/// (a parked car), and a few have no path (as from an older Frigate).
fn path_for(rng: &mut Rng, n: usize, label: &str, start: f64, length: f64) -> Value {
    if n % 11 == 5 {
        return Value::Null;
    }
    let round = |v: f64| (v * 10_000.0).round() / 10_000.0;
    let (x0, y0) = (0.1 + rng.unit() * 0.8, 0.45 + rng.unit() * 0.5);
    if n % 7 == 4 || label == "package" {
        return json!([
            [[round(x0), round(y0)], start],
            [[round(x0 + 0.004), round(y0)], start + 1.0]
        ]);
    }
    // Across the frame, bending on the way.
    let (x1, y1) = (1.0 - x0 + (rng.unit() - 0.5) * 0.2, 0.4 + rng.unit() * 0.55);
    let bend = (rng.unit() - 0.5) * 0.5;
    let points = 4 + (rng.next() % 8) as usize;
    let mut path = Vec::new();
    for i in 0..points {
        let k = i as f64 / (points - 1) as f64;
        let x = x0 + (x1 - x0) * k;
        let y = y0 + (y1 - y0) * k + bend * (k * std::f64::consts::PI).sin() * 0.5;
        path.push(json!([
            [round(x.clamp(0.0, 1.0)), round(y.clamp(0.0, 1.0))],
            start + length * k * 0.9
        ]));
    }
    Value::Array(path)
}

/// A tracked object's lifecycle, as `/api/timeline?source_id=` gives it:
/// seen, into a zone, perhaps still, gone; boxes as fractions [x, y, w, h].
fn timeline_for(event: &Value) -> Vec<Value> {
    let start = event["start_time"].as_f64().unwrap_or(0.0);
    let end = event["end_time"].as_f64().unwrap_or(start);
    let path = event["data"]["path_data"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let at = |k: f64| {
        let i = ((path.len().max(1) - 1) as f64 * k).round() as usize;
        let p = path.get(i).map_or((0.5, 0.8), |p| {
            (
                p[0][0].as_f64().unwrap_or(0.5),
                p[0][1].as_f64().unwrap_or(0.8),
            )
        });
        let (w, h) = (0.06 + k * 0.04, 0.18 + k * 0.08);
        json!([p.0 - w / 2.0, (p.1 - h).max(0.0), w, h])
    };
    let entry = |kind: &str, k: f64, extra: Value| {
        let mut data = json!({
            "box": at(k), "label": event["label"], "sub_label": null,
            "region": [0.2, 0.2, 0.5, 0.6], "attribute": "",
            "score": 0.62 + k * 0.3, "computed_score": 0.6 + k * 0.3, "top_score": 0.92,
        });
        if let (Value::Object(d), Value::Object(e)) = (&mut data, extra) {
            d.extend(e);
        }
        json!({"timestamp": start + (end - start) * k, "camera": event["camera"],
               "source": "tracked_object", "source_id": event["id"],
               "class_type": kind, "data": data})
    };
    let mut steps = vec![
        entry("visible", 0.0, json!({})),
        entry("entered_zone", 0.3, json!({"zones": event["zones"]})),
    ];
    if path.len() == 2 {
        steps.push(entry("stationary", 0.5, json!({})));
    }
    steps.push(entry("gone", 1.0, json!({})));
    steps
}

fn config() -> Value {
    let mut cameras = serde_json::Map::new();
    for (order, (name, friendly, zones, labels)) in CAMERAS.iter().enumerate() {
        let zones: serde_json::Map<String, Value> = zones
            .iter()
            .map(|z| {
                (
                    (*z).to_owned(),
                    json!({"coordinates": "0,0,1,0,1,1,0,1", "objects": []}),
                )
            })
            .collect();
        cameras.insert(
            (*name).to_owned(),
            json!({
                "name": name, "enabled": true, "enabled_in_config": true,
                "friendly_name": friendly,
                "ui": {"order": order, "dashboard": true},
                "live": {"streams": {"Main": name, "Sub": format!("{name}_sub")}, "height": 720},
                "detect": {"enabled": true, "width": 1280, "height": 720, "fps": 5},
                "record": {"enabled": true}, "snapshots": {"enabled": true},
                "audio": {"enabled": false},
                "objects": {"track": labels},
                "zones": zones,
                // The driveway camera turns: Perch shows its PTZ pad.
                "onvif": {"host": if *name == "driveway" { "192.0.2.10" } else { "" }},
            }),
        );
    }
    json!({
        "cameras": cameras,
        // Frigate's camera groups: cameras, a UI icon name, and an order.
        "camera_groups": {
            "outside": {"cameras": ["driveway", "backyard"], "icon": "LuTrees", "order": 1},
            "entrances": {"cameras": ["front_door", "driveway"], "icon": "LuDoorOpen", "order": 0},
        },
        "objects": {"track": ["person"]},
        "genai": {"provider": "ollama", "model": "llava"},
        "semantic_search": {"enabled": true},
        "face_recognition": {"enabled": true},
        "lpr": {"enabled": true},
        "version": "0.17.0",
    })
}

/// Whether the backyard camera is down at `t`: it drops out for two and a
/// half minutes in every ten, starting 30 seconds after the mock starts, so
/// Perch's offline path (and its one-minute wait) gets exercised.
fn backyard_down(state: &State, t: f64) -> bool {
    let into = (t - state.started - 30.0).rem_euclid(600.0);
    t - state.started >= 30.0 && into < 150.0
}

/// Frigate's `/api/stats` as it was at `t`: figures that drift (CPU, GPU,
/// temperatures, inference speed), and the backyard camera dropping out on
/// a schedule.
fn stats_at(state: &State, t: f64) -> Value {
    // Frigate refreshes its stats every 15 seconds.
    let t = if state.fault("server") == "stuck" {
        t.min(state.stuck_at)
    } else {
        t
    };
    let t = (t / 15.0).floor() * 15.0;
    let wave = |period: f64, phase: f64| ((t / period) + phase).sin();
    let mut cameras = serde_json::Map::new();
    let mut cpu = serde_json::Map::new();
    let system_cpu = 28.0 + 12.0 * wave(180.0, 0.0) + 5.0 * wave(41.0, 1.0);
    cpu.insert(
        "frigate.full_system".into(),
        json!({"cpu": format!("{system_cpu:.1}"), "mem": format!("{:.1}", 46.0 + 3.0 * wave(600.0, 0.5))}),
    );
    for (i, (name, ..)) in CAMERAS.iter().enumerate() {
        let pid = 1000 + i as u64 * 10;
        let down = match state.fault(name) {
            "offline" => true,
            "ok" => *name == "backyard" && backyard_down(state, t),
            _ => false,
        };
        let skipped = if state.fault(name) == "skipping" {
            5.0
        } else if i == 1 {
            0.2
        } else {
            0.0
        };
        let fps = |v: f64| if down { 0.0 } else { v };
        cameras.insert(
            (*name).to_owned(),
            json!({"camera_fps": fps(5.0), "process_fps": fps(5.0),
                   "detection_fps": fps(((0.4 * i as f64 + 0.3 * wave(60.0, i as f64)) * 100.0).round().abs() / 100.0),
                   "skipped_fps": fps(skipped), "detection_enabled": true,
                   "pid": pid, "capture_pid": if down { Value::Null } else { json!(pid + 1) },
                   "ffmpeg_pid": pid + 2, "audio_rms": 0.0, "audio_dBFS": 0,
                   "connection_quality": if down { "unusable" } else if i == 1 { "fair" } else { "excellent" },
                   "expected_fps": 5, "reconnects_last_hour": i64::from(down) + if i == 1 { 2 } else { 0 }, "stalls_last_hour": if i == 1 { 5 } else { 0 }}),
        );
        cpu.insert(pid.to_string(), json!({"cpu": "3.5", "mem": "1.1"}));
        cpu.insert((pid + 1).to_string(), json!({"cpu": "1.2", "mem": "0.4"}));
        cpu.insert((pid + 2).to_string(), json!({"cpu": "4.8", "mem": "0.9"}));
    }
    cpu.insert("200".into(), json!({"cpu": "6.1", "mem": "1.7"}));
    for (pid, use_of_cpu) in [
        ("300", "2.0"),
        ("301", "0.9"),
        ("302", "1.1"),
        ("303", "0.3"),
    ] {
        cpu.insert(pid.into(), json!({"cpu": use_of_cpu, "mem": "0.5"}));
    }
    cpu.insert(
        "100".into(),
        json!({"cpu": "2.7", "mem": "2.1", "cmdline": "python3 -u -m frigate"}),
    );
    let gpu = 22.0 + 10.0 * wave(240.0, 2.0);
    let recordings_used = 1_812_345.0 + (t - state.started) / 60.0;
    let total = 1_907_729.0;
    json!({
        "cameras": cameras,
        "detectors": {"coral": {"inference_speed": ((8.4 + 1.6 * wave(90.0, 0.3)) * 100.0).round() / 100.0,
                                "pid": 200, "detection_start": 0.0, "temperature": ((48.0 + 3.0 * wave(300.0, 0.0)) * 10.0).round() / 10.0,
                                "cpu": "6.1", "mem": "1.7"}},
        "gpu_usages": {"NVIDIA GeForce GTX 1650": {
            "vendor": "nvidia", "gpu": format!("{gpu:.2}%"), "mem": "31.4%", "enc": "0.0%",
            "dec": format!("{:.2}%", gpu * 0.8), "temp": format!("{:.1}", 54.0 + 4.0 * wave(240.0, 2.4)),
        }},
        "cpu_usages": cpu,
        "processes": {"go2rtc": {"pid": 300}, "recording": {"pid": 301}, "output": {"pid": 302}, "embeddings": {"pid": 303}},
        "embeddings": {
            "image_embedding_speed": 31.0 + 6.0 * wave(120.0, 1.0), "image_embedding": 0.2,
            "text_embedding_speed": 0.0, "text_embedding": 0.0,
            "face_recognition_speed": 18.0 + 3.0 * wave(150.0, 0.5), "face_recognition": 0.0,
            "review_description_speed": 4900.0 + 800.0 * wave(400.0, 0.0), "review_description_events_per_second": 0.01,
        },
        "camera_fps": 15.0, "process_fps": 15.0, "skipped_fps": 0.0, "detection_fps": 0.7,
        "service": {
            "uptime": (t - state.up_since).max(0.0) as i64,
            "version": "0.17.0-mock", "latest_version": "0.17.0",
            "last_updated": t as i64,
            "storage": {
                "/media/frigate/recordings": {"total": total, "used": recordings_used, "free": total - recordings_used, "mount_type": "ext4"},
                "/media/frigate/clips": {"total": total, "used": 22_110.0, "free": total - recordings_used, "mount_type": "ext4"},
                "/tmp/cache": {"total": 1000.0, "used": 42.0, "free": 958.0, "mount_type": "tmpfs"},
                "/dev/shm": {"total": 512.0, "used": 120.3, "free": 391.7, "mount_type": "tmpfs",
                             "available": 462.0, "camera_frame_size": 2.9, "shm_frame_count": 50, "min_shm": 108},
            },
        },
    })
}

fn stats(state: &State) -> Value {
    stats_at(state, now())
}

/// `/api/stats/history`: Frigate keeps its last 80 snapshots, 15 seconds
/// apart (no earlier than the mock's start, less a few minutes so there is
/// something to chart).
fn stats_history(state: &State) -> Value {
    let end = now();
    let first = (end - 79.0 * 15.0).max(state.started - 600.0);
    let mut out = Vec::new();
    let mut t = first;
    while t <= end {
        out.push(stats_at(state, t));
        t += 15.0;
    }
    Value::Array(out)
}

/// A day since 1970 as "2026-12-25".
fn date_of(day: i64) -> String {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{:02}", doy - (153 * mp + 2) / 5 + 1)
}

// ---- Requests ---------------------------------------------------------------

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or(""), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn split_url(url: &str) -> (String, BTreeMap<String, String>) {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let params = query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (decode(k), decode(v))
        })
        .collect();
    (decode(path), params)
}

fn list_param(q: &BTreeMap<String, String>, key: &str) -> Option<BTreeSet<String>> {
    q.get(key)
        .filter(|v| !v.is_empty() && v.as_str() != "all")
        .map(|v| v.split(',').map(str::to_owned).collect())
}

fn num(q: &BTreeMap<String, String>, key: &str) -> Option<f64> {
    q.get(key).and_then(|v| v.parse().ok())
}

fn matches(item: &Value, q: &BTreeMap<String, String>) -> bool {
    let any = |key: &str, values: &Value| {
        list_param(q, key).is_none_or(|want| match values {
            Value::Array(a) => a
                .iter()
                .any(|v| v.as_str().is_some_and(|s| want.contains(s))),
            Value::String(s) => want.contains(s),
            _ => false,
        })
    };
    let start = item["start_time"].as_f64().unwrap_or(0.0);
    any("cameras", &item["camera"])
        && any("camera", &item["camera"])
        && any(
            "labels",
            item.get("label").unwrap_or(&item["data"]["objects"]),
        )
        && any(
            "label",
            item.get("label").unwrap_or(&item["data"]["objects"]),
        )
        && any("zones", item.get("zones").unwrap_or(&item["data"]["zones"]))
        && any("sub_labels", &item["sub_label"])
        && any(
            "recognized_license_plate",
            &item["data"]["recognized_license_plate"],
        )
        && q.get("favorites")
            .is_none_or(|f| f != "1" || item["retain_indefinitely"] == true)
        && q.get("severity")
            .is_none_or(|s| item["severity"] == s.as_str())
        && q.get("reviewed")
            .is_none_or(|r| r != "0" || item["has_been_reviewed"] != true)
        && num(q, "after").is_none_or(|a| start >= a)
        && num(q, "before").is_none_or(|b| start < b)
}

fn page(items: Vec<Value>, q: &BTreeMap<String, String>) -> Value {
    let offset = num(q, "offset").unwrap_or(0.0) as usize;
    let limit = num(q, "limit").unwrap_or(100.0) as usize;
    Value::Array(items.into_iter().skip(offset).take(limit).collect())
}

type Reply = tiny_http::Response<Box<dyn Read + Send>>;

fn reply(status: u16, content_type: &str, body: Vec<u8>) -> Reply {
    let len = body.len();
    tiny_http::Response::new(
        tiny_http::StatusCode(status),
        vec![tiny_http::Header::from_bytes("Content-Type", content_type).unwrap()],
        Box::new(std::io::Cursor::new(body)) as Box<dyn Read + Send>,
        Some(len),
        None,
    )
}

fn json_reply(v: &Value) -> Reply {
    reply(200, "application/json", v.to_string().into_bytes())
}

fn ok() -> Reply {
    json_reply(&json!({"success": true, "message": "Done."}))
}

fn not_found() -> Reply {
    reply(
        404,
        "application/json",
        br#"{"success": false, "message": "Not found"}"#.to_vec(),
    )
}

/// A file from the media directory, with byte ranges for seeking.
fn file(path: &Path, range: Option<&str>) -> Reply {
    let Ok(data) = std::fs::read(path) else {
        return not_found();
    };
    let kind = match path.extension().and_then(|e| e.to_str()) {
        Some("mp4") => "video/mp4",
        Some("ts") => "video/mp2t",
        Some("m3u8") => "application/vnd.apple.mpegurl",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };
    let total = data.len();
    let span = range
        .and_then(|r| r.strip_prefix("bytes="))
        .and_then(|r| r.split_once('-'))
        .and_then(|(a, b)| {
            let a: usize = a.parse().ok()?;
            let b: usize = if b.is_empty() {
                total - 1
            } else {
                b.parse().ok()?
            };
            (a <= b && b < total).then_some((a, b))
        });
    let header = |k: &str, v: &str| tiny_http::Header::from_bytes(k, v).unwrap();
    match span {
        Some((a, b)) => {
            let part = data[a..=b].to_vec();
            let len = part.len();
            tiny_http::Response::new(
                tiny_http::StatusCode(206),
                vec![
                    header("Content-Type", kind),
                    header("Accept-Ranges", "bytes"),
                    header("Content-Range", &format!("bytes {a}-{b}/{total}")),
                ],
                Box::new(std::io::Cursor::new(part)) as Box<dyn Read + Send>,
                Some(len),
                None,
            )
        }
        None => {
            let mut r = reply(200, kind, data);
            r.add_header(header("Accept-Ranges", "bytes"));
            r
        }
    }
}

/// Which camera a path is about, by name; the first if none.
fn camera_in(path: &str) -> &'static str {
    CAMERAS
        .iter()
        .map(|c| c.0)
        .find(|c| path.contains(c))
        .unwrap_or(CAMERAS[0].0)
}

fn handle(state: &Mutex<State>, method: &str, url: &str, body: &str, range: Option<&str>) -> Reply {
    let (path, q) = split_url(url);
    let mut s = state.lock().unwrap();
    let media = s.media.clone();
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match (method, parts.as_slice()) {
        ("POST", ["mock", of, fault]) => {
            s.set_fault(of, fault);
            ok()
        }
        ("GET", ["api", "version"]) => reply(200, "text/plain", b"0.18.4-mock".to_vec()),
        ("GET", ["api", "config"]) => json_reply(&config()),
        // GitHub's answer about Perch itself, for PERCH_UPDATE_URL.
        ("GET", ["releases", "latest"]) => json_reply(&json!({ "tag_name": "v99.0.0" })),
        ("POST", ["api", "login"]) => {
            let mut r = ok();
            r.add_header(tiny_http::Header::from_bytes("Set-Cookie", "frigate_token=mock; Path=/").unwrap());
            r
        }
        ("GET" | "POST", ["api", "logout" | "restart"]) => ok(),
        ("GET", ["api", "profiles"]) => json_reply(&json!({
            "profiles": [{"name": "away", "friendly_name": "Away"}, {"name": "night", "friendly_name": "Night"}],
            "active_profile": if s.profile.is_empty() { Value::Null } else { json!(s.profile) },
            "last_activated": {},
        })),
        ("PUT", ["api", "camera", "*", "set", "profile"]) => {
            let body: Value = serde_json::from_str(body).unwrap_or_default();
            let to = body["value"].as_str().unwrap_or("none");
            // As Frigate does: yes, whether there is one or not.
            if matches!(to, "none" | "away" | "night") {
                s.profile = to.replace("none", "");
            }
            ok()
        }
        ("GET", ["api", "stats"]) => json_reply(&stats(&s)),
        ("GET", ["api", "stats", "history"]) => json_reply(&stats_history(&s)),
        // The last two weeks but a day, whatever zone is asked for.
        ("GET", ["api", "recordings", "summary"]) => {
            let today = (now() / 86_400.0) as i64;
            json_reply(&Value::Object(
                (0..14).filter(|d| *d != 5).map(|d| (date_of(today - d), json!(true))).collect(),
            ))
        }
        ("GET", ["api", _, "recordings", "summary"]) => {
            let today = (now() / 86_400.0) as i64;
            let hour_now = (now() / 3600.0) as i64 % 24;
            let days: Vec<Value> = (0..14)
                .filter(|d| *d != 5)
                .map(|d| {
                    let last = if d == 0 { hour_now } else { 23 };
                    let hours: Vec<Value> = (0..=last)
                        .rev()
                        .map(|h| {
                            let seen = if (7..21).contains(&h) { (h * 7 + d) % 5 } else { 0 };
                            json!({"hour": format!("{h:02}"), "events": seen, "objects": seen * 14,
                                   "motion": 900 + seen * 4000, "duration": if d == 0 && h == last { 1300 } else { 3600 }})
                        })
                        .collect();
                    json!({"day": date_of(today - d), "events": 20, "hours": hours})
                })
                .collect();
            json_reply(&json!(days))
        }
        // Keyed by friendly name, as Frigate does; the share is of the
        // recordings disk's total, and absent where there are none.
        ("GET", ["api", "recordings", "storage"]) => json_reply(&Value::Object(
            CAMERAS
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let usage = 300_000.0 + 200_000.0 * i as f64;
                    (c.1.to_owned(), json!({"usage": usage, "usage_percent": usage / 1_907_729.0 * 100.0,
                                            "bandwidth": 1500.0 + 400.0 * i as f64}))
                })
                .collect(),
        )),
        ("GET", ["api", "logs", service]) => json_reply(&json!({
            "totalLines": 4,
            "lines": [
                format!("{service}: mock Frigate started"),
                format!("{service}: {} cameras configured", CAMERAS.len()),
                format!("{service}: detector coral running"),
                format!("{service}: all good"),
            ],
        })),
        ("GET", ["api", "review", "summary"]) => {
            let count = |sev: &str, reviewed: bool| {
                s.reviews
                    .iter()
                    .filter(|r| r["severity"] == sev && r["start_time"].as_f64().unwrap_or(0.0) > now() - 86_400.0)
                    .filter(|r| !reviewed || r["has_been_reviewed"] == true)
                    .count()
            };
            json_reply(&json!({"last24Hours": {
                "total_alert": count("alert", false), "reviewed_alert": count("alert", true),
                "total_detection": count("detection", false), "reviewed_detection": count("detection", true),
            }}))
        }
        ("GET", ["api", "review", "activity", "motion"]) => {
            let after = num(&q, "after").unwrap_or(now() - 86_400.0);
            let before = num(&q, "before").unwrap_or(now()).min(now());
            let scale = num(&q, "scale").unwrap_or(300.0).max(30.0);
            let mut rng = Rng(0xB0B5 ^ (after as u64));
            let mut out = Vec::new();
            let mut t = after;
            while t < before {
                let busy = s.reviews.iter().any(|r| {
                    (r["start_time"].as_f64().unwrap_or(0.0) - t).abs() < scale
                        && q.get("cameras").is_none_or(|c| r["camera"] == c.as_str())
                });
                // Like Frigate, only buckets that had motion.
                let quiet = rng.unit();
                let motion = if busy { 50.0 + rng.unit() * 50.0 } else { quiet * 30.0 };
                t += scale;
                if !busy && quiet < 0.5 {
                    continue;
                }
                out.push(json!({"start_time": t - scale, "motion": motion.round(), "camera": q.get("cameras")}));
            }
            json_reply(&Value::Array(out))
        }
        ("GET", ["api", "review"]) => {
            let items = s.reviews.iter().filter(|r| matches(r, &q)).cloned().collect();
            json_reply(&page(items, &q))
        }
        ("GET", ["api", "review", id, "clip.mp4"]) => {
            let camera = s.reviews.iter().find(|r| r["id"] == *id).and_then(|r| r["camera"].as_str()).unwrap_or(CAMERAS[0].0);
            file(&media.join(camera).join("clip.mp4"), range)
        }
        ("GET", ["api", "review", id]) => s
            .reviews
            .iter()
            .find(|r| r["id"] == *id)
            .map_or_else(not_found, json_reply),
        ("POST", ["api", "reviews", "viewed"]) => {
            let ids: Value = serde_json::from_str(body).unwrap_or(Value::Null);
            let ids: Vec<&str> = ids["ids"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            for r in &mut s.reviews {
                if ids.iter().any(|i| r["id"] == *i) {
                    r["has_been_reviewed"] = json!(true);
                }
            }
            ok()
        }
        ("POST", ["api", "reviews", "delete"]) => ok(),
        ("POST", ["api", "review", "summarize", ..]) => reply(
            200,
            "application/json",
            json!({"summary": "**A quiet day.** A parcel was delivered to the front door in the morning, \
                              a car arrived in the driveway at lunchtime, and the backyard saw a cat and \
                              some birds. Nothing needs your attention."})
            .to_string()
            .into_bytes(),
        ),
        ("GET", ["api", "events"]) => {
            let mut items: Vec<Value> = s.events.iter().filter(|e| matches(e, &q)).cloned().collect();
            if q.get("has_snapshot").is_some_and(|v| v == "1") {
                items.retain(|e| e["has_snapshot"] == true);
            }
            let score = |e: &Value| e["data"]["score"].as_f64().unwrap_or(0.0);
            match q.get("sort").map(String::as_str) {
                Some("date_asc") => items.reverse(),
                Some("score_desc") => items.sort_by(|a, b| score(b).total_cmp(&score(a))),
                Some("score_asc") => items.sort_by(|a, b| score(a).total_cmp(&score(b))),
                _ => {}
            }
            json_reply(&page(items, &q))
        }
        // The latest of each label, the most seen label first.
        ("GET", ["api", "events", "explore"]) => {
            let limit = num(&q, "limit").unwrap_or(10.0) as usize;
            let mut labels: BTreeMap<&str, Vec<&Value>> = BTreeMap::new();
            for e in &s.events {
                labels.entry(e["label"].as_str().unwrap_or_default()).or_default().push(e);
            }
            let mut labels: Vec<_> = labels.into_values().collect();
            labels.sort_by_key(|of| std::cmp::Reverse(of.len()));
            let items = labels
                .iter()
                .flat_map(|of| {
                    of.iter().take(limit).map(|e| {
                        let mut e = (*e).clone();
                        e["event_count"] = json!(of.len());
                        e
                    })
                })
                .collect();
            json_reply(&Value::Array(items))
        }
        ("GET", ["api", "events", "search"]) if q.get("search_type").is_some_and(|t| t == "similarity") => {
            // Like the chosen object: the same kind of thing, it first.
            let Some(chosen) = q.get("event_id").and_then(|id| s.events.iter().find(|e| e["id"] == id.as_str())) else {
                return not_found();
            };
            let mut items: Vec<Value> = s
                .events
                .iter()
                .filter(|e| e["label"] == chosen["label"] && matches(e, &q))
                .cloned()
                .collect();
            items.sort_by_key(|e| e["id"] != chosen["id"]);
            json_reply(&page(items, &q))
        }
        ("GET", ["api", "events", "search"]) => {
            let query = q.get("query").map(|s| s.to_lowercase()).unwrap_or_default();
            let items = s
                .events
                .iter()
                .filter(|e| {
                    query.split_whitespace().any(|w| {
                        e["label"].as_str().is_some_and(|l| w.contains(l) || l.contains(w))
                            || e["data"]["description"].as_str().is_some_and(|d| d.to_lowercase().contains(w))
                    })
                })
                .cloned()
                .collect();
            json_reply(&page(items, &q))
        }
        ("GET", ["api", "events", id]) => s
            .events
            .iter()
            .find(|e| e["id"] == *id)
            .map_or_else(not_found, json_reply),
        ("GET", ["api", "events", id, file_name]) => {
            let camera = s.events.iter().find(|e| e["id"] == *id).and_then(|e| e["camera"].as_str()).unwrap_or(CAMERAS[0].0);
            let name = if file_name.ends_with(".mp4") { "clip.mp4" } else if file_name.contains("thumb") { "thumb.webp" } else { "snapshot.jpg" };
            file(&media.join(camera).join(name), range)
        }
        (_, ["api", "events", ..] | ["api", "camera", ..]) => ok(),
        ("GET", ["api", "sub_labels"]) => {
            let names: BTreeSet<&str> = s.events.iter().filter_map(|e| e["sub_label"].as_str()).collect();
            json_reply(&json!(names))
        }
        ("GET", ["api", "recognized_license_plates"]) => {
            let plates: BTreeSet<&str> = s
                .events
                .iter()
                .filter_map(|e| e["data"]["recognized_license_plate"].as_str())
                .collect();
            json_reply(&json!(plates))
        }
        ("GET", ["api", "profile"]) => {
            let role = if s.viewer { "viewer" } else { "admin" };
            json_reply(&json!({"username": role, "role": role, "allowed_cameras": []}))
        }
        // The face library is for admins only.
        (_, ["api", "faces", ..]) if s.viewer => reply(
            403,
            "application/json",
            br#"{"success": false, "message": "Access denied"}"#.to_vec(),
        ),
        ("GET", ["api", "faces"]) => json_reply(&json!(s.faces)),
        (_, ["api", "faces", ..]) => faces(&mut s, method, &parts[2..], body),
        ("GET", ["api", "timeline"]) => {
            let ids = list_param(&q, "source_id").unwrap_or_default();
            let mut steps: Vec<Value> = s
                .events
                .iter()
                .filter(|e| e["id"].as_str().is_some_and(|id| ids.contains(id)))
                .flat_map(timeline_for)
                .collect();
            steps.sort_by(|a, b| a["timestamp"].as_f64().unwrap_or(0.0).total_cmp(&b["timestamp"].as_f64().unwrap_or(0.0)));
            json_reply(&page(steps, &q))
        }
        ("GET", ["api", "exports"]) => {
            // Frigate names the case after the foreign key, `export_case`.
            let case = q.get("export_case_id").map(String::as_str);
            let items = s.exports.iter().filter(|e| match case {
                None => true,
                Some("unassigned") => e["export_case"].is_null(),
                Some(c) => e["export_case"] == c,
            });
            json_reply(&Value::Array(items.cloned().collect()))
        }
        ("POST", ["api", "exports", "reassign"]) => {
            let b: Value = serde_json::from_str(body).unwrap_or_default();
            let case = b["export_case_id"].clone();
            if !case.is_null() && !s.cases.iter().any(|c| c["id"] == case) {
                return reply(404, "application/json", br#"{"success": false, "message": "Export case not found."}"#.to_vec());
            }
            for e in &mut s.exports {
                if b["ids"].as_array().is_some_and(|ids| ids.contains(&e["id"])) {
                    e["export_case"] = case.clone();
                }
            }
            ok()
        }
        ("POST", ["api", "exports", "delete"]) => {
            let b: Value = serde_json::from_str(body).unwrap_or_default();
            s.exports.retain(|e| !b["ids"].as_array().is_some_and(|ids| ids.contains(&e["id"])));
            ok()
        }
        ("PATCH", ["api", "export", id, "rename"]) => {
            let b: Value = serde_json::from_str(body).unwrap_or_default();
            for e in s.exports.iter_mut().filter(|e| e["id"] == *id) {
                e["name"] = b["name"].clone();
            }
            ok()
        }
        ("POST", ["api", "export", camera, "start", start, "end", _]) => {
            let b: Value = serde_json::from_str(body).unwrap_or_default();
            let case = b["export_case_id"].clone();
            if !case.is_null() && !s.cases.iter().any(|c| c["id"] == case) {
                return reply(404, "application/json", br#"{"success": false, "message": "Export case not found"}"#.to_vec());
            }
            s.serial += 1;
            let id = format!("{camera}_{:06x}", s.serial);
            let name = b["name"].as_str().filter(|n| !n.is_empty()).map_or_else(|| id.clone(), str::to_owned);
            s.exports.push(json!({
                "id": id, "camera": camera, "name": name,
                "date": start.parse::<f64>().unwrap_or_else(|_| now()), "in_progress": false,
                "video_path": format!("/media/frigate/exports/{id}.mp4"),
                "thumb_path": format!("/media/frigate/clips/export/{id}.webp"),
                "export_case": case,
            }));
            reply(202, "application/json", json!({
                "success": true, "message": "Export queued.", "export_id": id, "status": "queued",
            }).to_string().into_bytes())
        }
        (_, ["api", "export" | "exports", ..]) => ok(),
        ("GET", ["api", "cases"]) => json_reply(&Value::Array(s.cases.clone())),
        ("POST", ["api", "cases"]) => {
            let b: Value = serde_json::from_str(body).unwrap_or_default();
            s.serial += 1;
            let case = json!({
                "id": format!("case{:08x}", s.serial), "name": b["name"], "description": b["description"],
                "created_at": now(), "updated_at": now(),
            });
            s.cases.insert(0, case.clone());
            json_reply(&case)
        }
        ("GET", ["api", "cases", id]) => s.cases.iter().find(|c| c["id"] == *id).map_or_else(not_found, json_reply),
        ("PATCH", ["api", "cases", id]) => {
            let b: Value = serde_json::from_str(body).unwrap_or_default();
            let Some(case) = s.cases.iter_mut().find(|c| c["id"] == *id) else { return not_found() };
            for key in ["name", "description"] {
                if !b[key].is_null() {
                    case[key] = b[key].clone();
                }
            }
            case["updated_at"] = json!(now());
            json_reply(&json!({"success": true, "message": "Successfully updated export case."}))
        }
        ("DELETE", ["api", "cases", id]) => {
            if !s.cases.iter().any(|c| c["id"] == *id) {
                return not_found();
            }
            s.cases.retain(|c| c["id"] != *id);
            if q.get("delete_exports").is_some_and(|v| v == "true") {
                s.exports.retain(|e| e["export_case"] != *id);
            } else {
                for e in s.exports.iter_mut().filter(|e| e["export_case"] == *id) {
                    e["export_case"] = Value::Null;
                }
            }
            json_reply(&json!({"success": true, "message": "Successfully deleted export case."}))
        }
        ("GET", ["api", camera, "recordings"]) => {
            // Ten-second segments over the last day, but for a gap between
            // three hours and two and a half hours ago.
            let after = num(&q, "after").unwrap_or(now() - 3600.0).max(s.started - 86_400.0);
            let before = num(&q, "before").unwrap_or(now()).min(now());
            let mut t = (after / 10.0).floor() * 10.0;
            let mut out = Vec::new();
            while t < before {
                let ago = s.started - t;
                if !(9000.0..10_800.0).contains(&ago) {
                    out.push(json!({
                        "id": format!("{t:.1}-{camera}"), "start_time": t, "end_time": t + 10.0,
                        "segment_size": 1.2, "motion": 0, "objects": 0, "motion_heatmap": null, "duration": 10.0,
                    }));
                }
                t += 10.0;
            }
            json_reply(&Value::Array(out))
        }
        ("GET", ["api", camera, "recordings", _, file_name]) if file_name.starts_with("snapshot.") => {
            file(&media.join(camera_in(camera)).join("snapshot.jpg"), range)
        }
        ("POST", ["api", camera, "search", "motion"]) => {
            let b: Value = serde_json::from_str(body).unwrap_or_default();
            let (start, end) = (b["start_time"].as_f64().unwrap_or(0.0), b["end_time"].as_f64().unwrap_or(0.0));
            if b["polygon_points"].as_array().is_none_or(|p| p.len() < 3) {
                return reply(400, "application/json", br#"{"success": false, "message": "Polygon must have at least 3 points"}"#.to_vec());
            }
            if start >= end {
                return reply(400, "application/json", br#"{"success": false, "message": "Start time must be before end time"}"#.to_vec());
            }
            s.serial += 1;
            let id = format!("motion{:06x}", s.serial);
            s.searches.insert(id.clone(), ((*camera).to_owned(), start, end, now(), false));
            json_reply(&json!({"success": true, "message": "Search job started", "job_id": id}))
        }
        ("GET", ["api", camera, "search", "motion", id]) => {
            let Some((cam, start, end, began, cancelled)) = s.searches.get(*id).cloned() else { return not_found() };
            if cam != *camera {
                return not_found();
            }
            // Done in four seconds; the moments are the camera's review
            // items in the period, found in time order.
            let progress = ((now() - began) / 4.0).clamp(0.0, 1.0);
            let scanned = start + (end - start) * progress;
            let mut rng = Rng(0x5EA2C4 ^ start as u64);
            let results: Vec<Value> = s.reviews.iter()
                .filter(|r| r["camera"] == cam)
                .filter_map(|r| r["start_time"].as_f64())
                .filter(|t| (start..=scanned.min(end)).contains(t))
                .map(|t| json!({"timestamp": t + 2.0, "change_percentage": ((20.0 + rng.unit() * 60.0) * 10.0).round() / 10.0}))
                .collect();
            let status = if cancelled { "cancelled" } else if progress >= 1.0 { "success" } else { "running" };
            json_reply(&json!({
                "success": true, "status": status,
                "message": if status == "success" { "Search complete" } else { "Job processing" },
                "results": results, "total_frames_processed": (progress * 1000.0) as u64,
                "scanning_timestamp": scanned, "progress": progress,
            }))
        }
        ("POST", ["api", _, "search", "motion", id, "cancel"]) => {
            if let Some(job) = s.searches.get_mut(*id) {
                job.4 = true;
            }
            json_reply(&json!({"success": true, "message": "Search cancelled", "status": "cancelled"}))
        }
        ("GET", ["api", "vlm", "monitor"]) => json_reply(&json!([])),
        (_, ["api", "vlm", ..]) => ok(),
        ("POST", ["api", "chat", "completion"]) => chat(&s, body),
        // go2rtc's account of a stream. The front door has a speaker:
        // Perch shows its talk button.
        ("GET", ["api", "go2rtc", "streams", stream]) => {
            let mut medias = vec!["video, recvonly, H264", "audio, recvonly, PCMA/8000"];
            if *stream == "front_door" {
                medias.push("audio, sendonly, PCMA/8000");
            }
            json_reply(&json!({"producers": [{"medias": medias}], "consumers": []}))
        }
        ("GET", ["api", camera, "ptz", "info"]) => json_reply(&json!({
            "name": camera, "features": ["pt", "zoom", "pt-r-fov"], "presets": ["gate", "street"],
        })),
        // A frame from the recordings: the camera's picture, whatever the time.
        ("GET", ["api", camera, "recordings", _, file_name]) if file_name.starts_with("snapshot.") => {
            file(&media.join(camera_in(camera)).join("latest.jpg"), range)
        }
        ("GET", ["api", camera, file_name]) if file_name.starts_with("latest.") => {
            s.latest(camera, file_name, num(&q, "height").or(num(&q, "h")))
        }
        ("GET", ["api", camera, "start", _, "end", _, "clip.mp4"]) => file(&media.join(camera_in(camera)).join("clip.mp4"), range),
        ("GET", ["vod", camera, .., name]) => file(&media.join(camera_in(camera)).join("hls").join(name), range),
        ("GET", ["clips", ..]) => file(&media.join(camera_in(&path)).join("thumb.webp"), range),
        ("GET", ["exports", ..]) => file(&media.join(camera_in(&path)).join("clip.mp4"), range),
        (_, ["api", ..]) => ok(),
        _ => not_found(),
    }
}

/// Changes to the face library, as Frigate makes them.
fn faces(s: &mut State, method: &str, parts: &[&str], body: &str) -> Reply {
    let body: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let stamp = now();
    match (method, parts) {
        ("POST", ["train", name, "classify"]) => {
            let file = body["training_file"].as_str().unwrap_or("").to_owned();
            let train = s.faces.entry("train".into()).or_default();
            let Some(at) = train.iter().position(|f| *f == file) else {
                return not_found();
            };
            train.remove(at);
            s.faces
                .entry((*name).to_owned())
                .or_default()
                .push(format!("{name}-{stamp:.1}.webp"));
            ok()
        }
        ("POST", [name, "create"]) => {
            s.faces.entry(name.replace(' ', "_")).or_default();
            ok()
        }
        ("POST", [name, "register"]) => {
            s.faces
                .entry((*name).to_owned())
                .or_default()
                .push(format!("{name}-{stamp:.1}.webp"));
            ok()
        }
        ("POST", [name, "delete"]) => {
            let ids: Vec<&str> = body["ids"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if let Some(files) = s.faces.get_mut(*name) {
                files.retain(|f| !ids.contains(&f.as_str()));
                if files.is_empty() && *name != "train" {
                    s.faces.remove(*name);
                }
            }
            ok()
        }
        ("POST", [name, "reclassify"]) => {
            let (id, to) = (
                body["id"].as_str().unwrap_or(""),
                body["new_name"].as_str().unwrap_or(""),
            );
            if to.is_empty()
                || !s
                    .faces
                    .get_mut(*name)
                    .is_some_and(|f| f.iter().any(|x| x == id))
            {
                return not_found();
            }
            if let Some(files) = s.faces.get_mut(*name) {
                files.retain(|f| f != id);
            }
            s.faces
                .entry(to.to_owned())
                .or_default()
                .push(format!("{to}-{stamp:.1}.webp"));
            ok()
        }
        ("PUT", [name, "rename"]) => {
            let to = body["new_name"].as_str().unwrap_or("").to_owned();
            match s.faces.remove(*name) {
                Some(files) if !to.is_empty() => {
                    s.faces.insert(to, files);
                    ok()
                }
                _ => not_found(),
            }
        }
        _ => ok(),
    }
}

/// Frigate's chat streams a line of JSON at a time: the conversation with
/// its tool calls, then the answer in pieces.
fn chat(s: &State, body: &str) -> Reply {
    let request: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let mut messages = request["messages"].as_array().cloned().unwrap_or_default();
    let found: Vec<Value> = s
        .events
        .iter()
        .take(4)
        .map(|e| json!({"id": e["id"]}))
        .collect();
    messages.push(json!({"role": "assistant", "content": "",
        "tool_calls": [{"id": "call1", "type": "function", "function": {"name": "search_objects", "arguments": "{}"}}]}));
    messages.push(json!({"role": "tool", "tool_call_id": "call1", "content": Value::Array(found).to_string()}));
    let answer = "Today there were **4 visits**: a courier left a parcel at the front door, \
                  a car arrived in the driveway, a neighbour walked a dog past, and a cat \
                  crossed the backyard. Nothing unusual.";
    let mut lines = vec![json!({"type": "messages", "messages": messages}).to_string()];
    for word in answer.split_inclusive(' ') {
        lines.push(json!({"type": "content", "delta": word}).to_string());
    }
    reply(
        200,
        "application/x-ndjson",
        (lines.join("\n") + "\n").into_bytes(),
    )
}

// ---- WebSockets -------------------------------------------------------------

fn upgrade(
    request: tiny_http::Request,
) -> Option<tungstenite::WebSocket<Box<dyn tiny_http::ReadWrite + Send>>> {
    let key = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Sec-WebSocket-Key"))?
        .value
        .to_string();
    let accept = tungstenite::handshake::derive_accept_key(key.as_bytes());
    let response = tiny_http::Response::empty(101)
        .with_header(tiny_http::Header::from_bytes("Upgrade", "websocket").ok()?)
        .with_header(tiny_http::Header::from_bytes("Connection", "Upgrade").ok()?)
        .with_header(tiny_http::Header::from_bytes("Sec-WebSocket-Accept", accept).ok()?);
    let stream = request.upgrade("websocket", response);
    Some(tungstenite::WebSocket::from_raw_socket(
        stream,
        tungstenite::protocol::Role::Server,
        None,
    ))
}

/// A tracked object as Frigate's `events` topic sends it.
fn tracked(kind: &str, id: &str, camera: &str, label: &str) -> String {
    json!({
        "type": kind,
        "before": {"id": id, "camera": camera, "label": label, "false_positive": kind == "new"},
        "after": {"id": id, "camera": camera, "label": label, "false_positive": false,
                  "stationary": false, "active": true, "start_time": now()},
    })
    .to_string()
}

/// The alert Frigate makes of a tracked object, on its `reviews` topic.
fn alert(id: &str, camera: &str, label: &str) -> String {
    let item = json!({
        "id": format!("review-{id}"), "camera": camera, "severity": "alert",
        "start_time": now(), "end_time": null, "thumb_path": "",
        "data": {"detections": [id], "objects": [label], "zones": [], "audio": []},
    });
    json!({"type": "new", "before": item, "after": item}).to_string()
}

/// `--visits`: what comes and goes, over and over: seconds to wait first,
/// then the message. Someone at the front door, someone else in the back
/// yard meanwhile, and a dog; the front door's are alerts.
const VISITS: &[(u64, &str, &str, &str, &str)] = &[
    (5, "new", "a", "front_door", "person"),
    (1, "alert", "a", "front_door", "person"),
    (6, "new", "b", "backyard", "person"),
    (6, "end", "b", "backyard", "person"),
    (10, "end", "a", "front_door", "person"),
    (3, "new", "c", "front_door", "dog"),
    (1, "alert", "c", "front_door", "dog"),
    (5, "end", "c", "front_door", "dog"),
    (15, "update", "c", "front_door", "dog"),
];

/// An alert that starts (`began` none) or ends, kept among the reviews: its
/// update for the event socket, and its start.
fn alert_update(state: &Mutex<State>, began: Option<f64>) -> (Value, f64) {
    let start = began.unwrap_or_else(now);
    let id = format!("{start:.6}-alert");
    let item = json!({
        "id": id, "camera": "front_door", "start_time": start,
        "end_time": began.map(|_| now()), "severity": "alert", "has_been_reviewed": false,
        "thumb_path": format!("/media/frigate/clips/review/thumb-front_door-{id}.webp"),
        "data": {"detections": [], "objects": ["person"], "sub_labels": [], "zones": ["porch"], "audio": []},
    });
    let mut s = state.lock().unwrap();
    let before = s.reviews.iter().position(|r| r["id"] == id.as_str());
    let before = before.map_or(Value::Null, |i| s.reviews.remove(i));
    s.reviews.insert(0, item.clone());
    let kind = if began.is_some() { "end" } else { "new" };
    (
        json!({"type": kind, "before": before, "after": item}),
        start,
    )
}

/// What the server answers to everything (or to `/ws`) when at fault.
fn refuses(state: &Mutex<State>, path: &str) -> Option<u16> {
    match state.lock().unwrap().fault("server") {
        _ if path.starts_with("/mock/") => None,
        "error" => Some(502),
        "signin" => Some(401),
        "noevents" if path == "/ws" => Some(400),
        _ => None,
    }
}

/// Frigate's event socket: every camera's state, then the new state of
/// whatever Perch switches. Asked for its state again, a person is at the
/// front door. The stats come at once and each time Perch pings (every 15
/// seconds). With `alerts`, an alert starts at once, and another starts or
/// ends with each ping.
///
/// With `alert_after`, a person comes to the front door that many seconds
/// after Perch connects, and again each time it is due when Perch pings.
fn events_socket(
    request: tiny_http::Request,
    state: &Mutex<State>,
    visits: bool,
    alerts: bool,
    alert_after: Option<f64>,
) {
    let Some(mut ws) = upgrade(request) else {
        return;
    };
    let send = |ws: &mut tungstenite::WebSocket<_>, topic: &str, payload: &str| {
        ws.send(tungstenite::Message::text(
            json!({"topic": topic, "payload": payload}).to_string(),
        ))
    };
    for (camera, ..) in CAMERAS {
        for feature in [
            "detect",
            "recordings",
            "snapshots",
            "enabled",
            "motion",
            "review_alerts",
            "review_detections",
        ] {
            let _ = send(&mut ws, &format!("{camera}/{feature}/state"), "ON");
        }
        let _ = send(&mut ws, &format!("{camera}/audio/state"), "OFF");
    }
    let _ = send(&mut ws, "front_door/motion", "ON");
    let _ = send(&mut ws, "front_door/all", "1");
    // Nothing Perch sends is read meanwhile.
    if visits {
        for round in 0.. {
            for (wait, kind, id, camera, label) in VISITS {
                std::thread::sleep(Duration::from_secs(*wait));
                let id = format!("{round}-{id}");
                let (topic, message) = match *kind {
                    "alert" => ("reviews", alert(&id, camera, label)),
                    _ => ("events", tracked(kind, &id, camera, label)),
                };
                println!("visit: {kind} {label} {camera}");
                if send(&mut ws, topic, &message).is_err() {
                    return;
                }
            }
        }
    }
    let mut asked = false;
    let mut began = None;
    let mut alert = |ws: &mut tungstenite::WebSocket<_>| {
        if alerts {
            let (update, start) = alert_update(state, began);
            began = began.is_none().then_some(start);
            let _ = send(ws, "reviews", &update.to_string());
        }
    };
    alert(&mut ws);
    let latest = || stats(&state.lock().unwrap()).to_string();
    let _ = send(&mut ws, "stats", &latest());
    let mut alerted = now();
    loop {
        // Perch pings every 15 seconds: a fault closes the socket then.
        if refuses(state, "/ws").is_some() {
            return;
        }
        if let Some(wait) = alert_after.filter(|w| alerted + w <= now()) {
            alerted = now();
            let id = format!("{alerted:.6}-alert");
            let after = json!({
                "id": id, "camera": "front_door", "start_time": alerted, "end_time": null,
                "severity": "alert", "has_been_reviewed": false, "thumb_path": "",
                "data": {"detections": [], "objects": ["person"], "sub_labels": [],
                         "zones": ["porch"], "audio": []},
            });
            let update = json!({"type": "new", "before": after, "after": after}).to_string();
            eprintln!("alert {id} after {wait} s");
            let _ = send(&mut ws, "reviews", &update);
        }
        // Answer "camera/feature/set" with its new state, as Frigate does.
        match ws.read() {
            Ok(tungstenite::Message::Text(t)) => {
                let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
                if let (Some(topic), Some(payload)) = (v["topic"].as_str(), v["payload"].as_str()) {
                    // Told to a PTZ camera: said, for tests to check.
                    if topic.ends_with("/ptz") {
                        eprintln!("{topic} {payload}");
                    }
                    if topic == "onConnect" {
                        if std::mem::replace(&mut asked, true) {
                            let id = format!("{}-person", now());
                            let message = tracked("new", &id, "front_door", "person");
                            let _ = send(&mut ws, "events", &message);
                        }
                    } else if let Some(base) = topic.strip_suffix("/set") {
                        let _ = send(&mut ws, &format!("{base}/state"), payload);
                    }
                }
            }
            Ok(tungstenite::Message::Close(_))
            | Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed) => {
                return
            }
            Err(tungstenite::Error::Io(e))
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => return,
            Ok(tungstenite::Message::Ping(_)) => {
                alert(&mut ws);
                let _ = send(&mut ws, "stats", &latest());
            }
            Ok(_) => {}
        }
    }
}

/// How long the live video made by tools/mock-frigate-media.sh is.
const LIVE_SECONDS: f64 = 600.0;

/// go2rtc's MSE socket: the codec, then the camera's ten minutes of
/// fragmented MP4 in real time, a frame to a fragment.
fn live_socket(request: tiny_http::Request, media: &Path, src: &str) {
    let camera = camera_in(src);
    let name = if src.ends_with("_sub") {
        "sub.mp4"
    } else {
        "live.mp4"
    };
    let Ok(data) = std::fs::read(media.join(camera).join(name)) else {
        return;
    };
    let Some(mut ws) = upgrade(request) else {
        return;
    };
    // The client offers its codecs first.
    let _ = ws.read();
    let codec = json!({"type": "mse", "value": "video/mp4; codecs=\"avc1.64001F\""});
    if ws
        .send(tungstenite::Message::text(codec.to_string()))
        .is_err()
    {
        return;
    }
    // Top-level boxes: ftyp and moov at once, then each moof+mdat.
    let mut boxes = Vec::new();
    let mut at = 0;
    while at + 8 <= data.len() {
        let size = u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        if size < 8 || at + size > data.len() {
            break;
        }
        boxes.push((&data[at + 4..at + 8], &data[at..at + size]));
        at += size;
    }
    let fragments = boxes.iter().filter(|(kind, _)| *kind == b"mdat").count();
    let start = std::time::Instant::now();
    let mut sent = 0.0;
    let mut chunk = Vec::new();
    for (kind, bytes) in boxes {
        chunk.extend_from_slice(bytes);
        if kind == b"mdat" || kind == b"moov" {
            if ws
                .send(tungstenite::Message::binary(std::mem::take(&mut chunk)))
                .is_err()
            {
                return;
            }
            if kind == b"mdat" {
                sent += 1.0;
                let due = Duration::from_secs_f64(LIVE_SECONDS * sent / fragments as f64);
                std::thread::sleep(due.saturating_sub(start.elapsed()));
            }
        }
    }
}

/// go2rtc's WebRTC socket, for talking to a camera: the mock has no WebRTC,
/// so it refuses the offer as go2rtc would for a camera that is busy.
fn talk_socket(request: tiny_http::Request) {
    let Some(mut ws) = upgrade(request) else {
        return;
    };
    let _ = ws.read();
    let refusal = json!({"type": "error", "value": "streams: the mock has no speaker"});
    let _ = ws.send(tungstenite::Message::text(refusal.to_string()));
    let _ = ws.read();
}

/// The mock's session token, as `/api/login` hands it out, in a Bearer or
/// the `frigate_token` cookie.
fn signed_in(headers: &[tiny_http::Header]) -> bool {
    headers.iter().any(|h| {
        let value = h.value.as_str();
        (h.field.equiv("Authorization") && value == "Bearer mock")
            || (h.field.equiv("Cookie")
                && value.split(';').any(|c| c.trim() == "frigate_token=mock"))
    })
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut port = 5055u16;
    let mut required: Option<(String, String)> = None;
    let mut viewer = false;
    let mut auth = false;
    let mut visits = false;
    let mut refuse_websockets = false;
    let mut alerts = false;
    let mut alert_after = None;
    let mut media = PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/mock-frigate"
    ));
    while let Some(a) = args.next() {
        match a.as_str() {
            "--port" => port = args.next().and_then(|p| p.parse().ok()).expect("--port N"),
            "--media" => media = PathBuf::from(args.next().expect("--media DIR")),
            "--require-header" => {
                let h = args.next().expect("--require-header 'Name: value'");
                let (n, v) = h.split_once(':').expect("--require-header 'Name: value'");
                required = Some((n.trim().to_owned(), v.trim().to_owned()));
            }
            "--viewer" => viewer = true,
            // As Frigate on its authenticated port: everything but the
            // login wants the session token, as a cookie or a Bearer.
            "--auth" => auth = true,
            "--visits" => visits = true,
            // As a proxy that drops the Upgrade header: every WebSocket
            // (events and live video) is refused with a 400.
            "--refuse-websockets" => refuse_websockets = true,
            // Alerts keep starting and ending while Perch is connected.
            "--alerts" => alerts = true,
            "--alert-after" => {
                alert_after = args.next().and_then(|s| s.parse().ok());
                assert!(alert_after.is_some(), "--alert-after SECONDS");
            }
            _ => {
                eprintln!(
                    "usage: mock_frigate [--port N] [--media DIR] [--require-header 'Name: value'] [--viewer] [--auth] [--visits] [--refuse-websockets] [--alerts] [--alert-after SECONDS]"
                );
                std::process::exit(2);
            }
        }
    }
    if !media.join("backyard/still/moved-small.jpg").exists() {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mock-frigate-media.sh");
        let status = std::process::Command::new(script)
            .arg(&media)
            .status()
            .expect("run ffmpeg");
        assert!(status.success(), "making the mock's media failed");
    }
    let state = Arc::new(Mutex::new(build(now(), media.clone(), viewer)));
    let server = tiny_http::Server::http(("127.0.0.1", port)).expect("listen");
    eprintln!("mock Frigate on http://127.0.0.1:{port}");
    for mut request in server.incoming_requests() {
        let state = Arc::clone(&state);
        let media = media.clone();
        let required = required.clone();
        std::thread::spawn(move || {
            if let Some((name, value)) = &required {
                let present = request.headers().iter().any(|h| {
                    h.field.as_str().as_str().eq_ignore_ascii_case(name)
                        && h.value.as_str() == value
                });
                if !present {
                    let _ = request.respond(tiny_http::Response::empty(403));
                    return;
                }
            }
            let url = request.url().to_owned();
            let method = request.method().as_str().to_owned();
            let (path, q) = split_url(&url);
            if auth && path != "/api/login" && !signed_in(request.headers()) {
                let _ = request.respond(tiny_http::Response::empty(401));
                return;
            }
            if let Some(status) = refuses(&state, &path) {
                let _ = request.respond(tiny_http::Response::empty(status));
                return;
            }
            if refuse_websockets && (path == "/ws" || path == "/live/mse/api/ws") {
                let _ = request.respond(tiny_http::Response::empty(400));
                return;
            }
            if path == "/ws" {
                return events_socket(request, &state, visits, alerts, alert_after);
            }
            if path == "/live/webrtc/api/ws" {
                return talk_socket(request);
            }
            if path == "/live/mse/api/ws" {
                let src = q.get("src").cloned().unwrap_or_default();
                return live_socket(request, &media, &src);
            }
            let mut body = String::new();
            let _ = request.as_reader().read_to_string(&mut body);
            let range = request
                .headers()
                .iter()
                .find(|h| h.field.equiv("Range"))
                .map(|h| h.value.to_string());
            let response = handle(&state, &method, &url, &body, range.as_deref());
            let _ = request.respond(response);
            let _ = std::io::stderr().flush();
        });
    }
}
