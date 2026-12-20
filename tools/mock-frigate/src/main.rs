//! A stand-in Frigate for tests and screenshots: the HTTP API Perch uses, the
//! event WebSocket, and go2rtc's MSE WebSocket, over made-up cameras that
//! show test patterns. Nothing here is anyone's real data.
//!
//!   cargo run --manifest-path tools/mock-frigate/Cargo.toml -- [--port 5055] [--media DIR]
//!       [--require-header 'Name: value']
//!
//! `--require-header` refuses (403) any request without that header, as a
//! proxy in front of Frigate that wants an access token would.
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
    media: PathBuf,
}

fn build(started: f64, media: PathBuf) -> State {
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
        events.push(json!({
            "id": event_id, "camera": camera, "label": label, "sub_label": null,
            "start_time": start, "end_time": start + length,
            "top_score": score, "score": score, "false_positive": false,
            "has_clip": true, "has_snapshot": true, "retain_indefinitely": n == 3,
            "zones": [zone], "plus_id": null, "thumbnail": null,
            "data": {
                "type": "object", "score": score, "top_score": score,
                "box": [0.4, 0.3, 0.1, 0.3], "region": [0.3, 0.2, 0.4, 0.5],
                "description": if alert { summary } else { "" },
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
               "thumb_path": "/media/frigate/clips/export/driveway_export1.webp"}),
        json!({"id": "front_door_export1", "camera": "front_door", "name": "Parcel delivery",
               "date": started - 86_400.0, "in_progress": false,
               "video_path": "/media/frigate/exports/front_door_export1.mp4",
               "thumb_path": "/media/frigate/clips/export/front_door_export1.webp"}),
    ];
    State {
        started,
        reviews,
        events,
        exports,
        media,
    }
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
        "version": "0.17.0",
    })
}

fn stats(state: &State) -> Value {
    let mut cameras = serde_json::Map::new();
    let mut cpu = serde_json::Map::new();
    for (i, (name, ..)) in CAMERAS.iter().enumerate() {
        let pid = 1000 + i as u64 * 10;
        cameras.insert(
            (*name).to_owned(),
            json!({"camera_fps": 15.0, "process_fps": 5.0, "detection_fps": 0.4 * i as f64,
                   "skipped_fps": 0.0, "pid": pid, "capture_pid": pid + 1, "ffmpeg_pid": pid + 2,
                   "audio_dBFS": 0}),
        );
        cpu.insert((pid + 1).to_string(), json!({"cpu": "1.2", "mem": "0.4"}));
        cpu.insert((pid + 2).to_string(), json!({"cpu": "4.8", "mem": "0.9"}));
    }
    cpu.insert("200".into(), json!({"cpu": "6.1", "mem": "1.7"}));
    json!({
        "cameras": cameras,
        "detectors": {"coral": {"inference_speed": 8.4, "pid": 200, "detection_start": 0.0}},
        "gpu_usages": {"amd-vaapi": {"gpu": "11.0%", "mem": "7.5%", "enc": "", "dec": "9.0%"}},
        "cpu_usages": cpu,
        "processes": {},
        "service": {
            "uptime": (now() - state.started) as i64 + 3 * 86_400,
            "version": "0.17.0-mock", "latest_version": "0.17.0",
            "last_updated": now() as i64,
            "storage": {
                "/media/frigate/recordings": {"total": 1_907_729.0, "used": 812_345.0, "free": 1_095_384.0, "mount_type": "ext4"},
                "/media/frigate/clips": {"total": 1_907_729.0, "used": 22_110.0, "free": 1_095_384.0, "mount_type": "ext4"},
                "/tmp/cache": {"total": 1000.0, "used": 42.0, "free": 958.0, "mount_type": "tmpfs"},
            },
        },
    })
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
        ("GET", ["api", "version"]) => reply(200, "text/plain", b"0.17.0-mock".to_vec()),
        ("GET", ["api", "config"]) => json_reply(&config()),
        ("POST", ["api", "login"]) => {
            let mut r = ok();
            r.add_header(tiny_http::Header::from_bytes("Set-Cookie", "frigate_token=mock; Path=/").unwrap());
            r
        }
        ("GET" | "POST", ["api", "logout" | "restart"]) => ok(),
        ("GET", ["api", "stats"]) => json_reply(&stats(&s)),
        ("GET", ["api", "recordings", "storage"]) => json_reply(&Value::Object(
            CAMERAS
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let usage = 120_000.0 + 90_000.0 * i as f64;
                    (c.0.to_owned(), json!({"usage": usage, "usage_percent": usage / 8123.45, "bandwidth": 1500.0 + 400.0 * i as f64}))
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
        ("GET", ["api", "exports"]) => json_reply(&Value::Array(s.exports.clone())),
        (_, ["api", "export" | "exports", ..]) => ok(),
        ("GET", ["api", "vlm", "monitor"]) => json_reply(&json!([])),
        (_, ["api", "vlm", ..]) => ok(),
        ("POST", ["api", "chat", "completion"]) => chat(&s, body),
        ("GET", ["api", camera, "ptz", "info"]) => json_reply(&json!({
            "name": camera, "features": ["pt", "zoom", "pt-r-fov"], "presets": ["gate", "street"],
        })),
        // A frame from the recordings: the camera's picture, whatever the time.
        ("GET", ["api", camera, "recordings", _, file_name]) if file_name.starts_with("snapshot.") => {
            file(&media.join(camera_in(camera)).join("latest.jpg"), range)
        }
        ("GET", ["api", camera, file_name]) if file_name.starts_with("latest.") => {
            let name = if file_name.contains("webp") { "latest.webp" } else { "latest.jpg" };
            file(&media.join(camera_in(camera)).join(name), range)
        }
        ("GET", ["api", camera, "start", _, "end", _, "clip.mp4"]) => file(&media.join(camera_in(camera)).join("clip.mp4"), range),
        ("GET", ["vod", camera, .., name]) => file(&media.join(camera_in(camera)).join("hls").join(name), range),
        ("GET", ["clips", ..]) => file(&media.join(camera_in(&path)).join("thumb.webp"), range),
        ("GET", ["exports", ..]) => file(&media.join(camera_in(&path)).join("clip.mp4"), range),
        (_, ["api", ..]) => ok(),
        _ => not_found(),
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

/// Frigate's event socket: every camera's state, then the new state of
/// whatever Perch switches.
fn events_socket(request: tiny_http::Request) {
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
    loop {
        // Answer "camera/feature/set" with its new state, as Frigate does.
        match ws.read() {
            Ok(tungstenite::Message::Text(t)) => {
                let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
                if let (Some(topic), Some(payload)) = (v["topic"].as_str(), v["payload"].as_str()) {
                    if let Some(base) = topic.strip_suffix("/set") {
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
            Ok(_) => {}
        }
    }
}

/// go2rtc's MSE socket: the codec, then the camera's fragmented MP4 in real
/// time, a fragment a second.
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
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut port = 5055u16;
    let mut required: Option<(String, String)> = None;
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
            _ => {
                eprintln!(
                    "usage: mock_frigate [--port N] [--media DIR] [--require-header 'Name: value']"
                );
                std::process::exit(2);
            }
        }
    }
    if !media.join("backyard").join("live.mp4").exists() {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mock-frigate-media.sh");
        let status = std::process::Command::new(script)
            .arg(&media)
            .status()
            .expect("run ffmpeg");
        assert!(status.success(), "making the mock's media failed");
    }
    let state = Arc::new(Mutex::new(build(now(), media.clone())));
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
            if path == "/ws" {
                return events_socket(request);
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
