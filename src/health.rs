use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;

pub const RECORD_DIR: &str = "/media/frigate/recordings";

pub const HISTORY_SPAN_SECONDS: f64 = 3.0 * 3600.0;

const FRIGATE_CALLS_UNUSABLE_BELOW_FPS: f64 = 0.1;

pub fn number(v: &Value) -> Option<f64> {
    let n = match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().trim_end_matches('%').trim().parse::<f64>().ok(),
        _ => None,
    }?;
    n.is_finite().then_some(n)
}

fn or_minus_one(n: Option<f64>) -> Value {
    json!(n.map_or(-1.0, |n| {
        let r = (n * 100.0).round() / 100.0;
        if r.is_finite() {
            r
        } else {
            n
        }
    }))
}

fn object(v: &Value) -> Option<&Map<String, Value>> {
    v.as_object()
}

fn mean(values: impl Iterator<Item = f64>) -> Option<f64> {
    let (sum, n) = values.fold((0.0, 0u32), |(s, n), v| (s + v, n + 1));
    (n > 0).then(|| sum / f64::from(n))
}

pub fn system_usage(stats: &Value) -> (Option<f64>, Option<f64>) {
    let s = &stats["cpu_usages"]["frigate.full_system"];
    (number(&s["cpu"]), number(&s["mem"]))
}

fn usage_of_pid(stats: &Value, pid: &Value) -> (Option<f64>, Option<f64>) {
    let key = match pid {
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        _ => return (None, None),
    };
    let u = &stats["cpu_usages"][key.as_str()];
    (number(&u["cpu"]), number(&u["mem"]))
}

pub fn detectors(stats: &Value) -> Vec<Value> {
    let Some(all) = object(&stats["detectors"]) else {
        return Vec::new();
    };
    all.iter()
        .map(|(name, d)| {
            let (cpu, mem) = usage_of_pid(stats, &d["pid"]);
            json!({
                "name": name,
                "speed": or_minus_one(number(&d["inference_speed"])),
                "temperature": or_minus_one(number(&d["temperature"])),
                "cpu": or_minus_one(number(&d["cpu"]).or(cpu)),
                "mem": or_minus_one(number(&d["mem"]).or(mem)),
            })
        })
        .collect()
}

pub fn processors(stats: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for (key, kind, usage) in [("gpu_usages", "gpu", "gpu"), ("npu_usages", "npu", "npu")] {
        let Some(all) = object(&stats[key]) else {
            continue;
        };
        for (name, g) in all {
            out.push(json!({
                "name": name,
                "kind": kind,
                "usage": or_minus_one(number(&g[usage])),
                "mem": or_minus_one(number(&g["mem"]).filter(|m| *m >= 0.0)),
                "enc": or_minus_one(number(&g["enc"]).filter(|m| *m >= 0.0)),
                "dec": or_minus_one(number(&g["dec"]).filter(|m| *m >= 0.0)),
                "temperature": or_minus_one(number(&g["temp"])),
            }));
        }
    }
    out
}

fn present(rows: &[Value], key: &str) -> Vec<f64> {
    rows.iter()
        .filter_map(|r| r[key].as_f64())
        .filter(|v| *v >= 0.0)
        .collect()
}

fn processor_summary(stats: &Value) -> (Option<f64>, Option<f64>) {
    let rows = processors(stats);
    (
        mean(present(&rows, "usage").into_iter()),
        present(&rows, "temperature").first().copied(),
    )
}

fn detector_summary(stats: &Value) -> (Option<f64>, Option<f64>) {
    let rows = detectors(stats);
    (
        mean(present(&rows, "speed").into_iter()),
        present(&rows, "temperature").first().copied(),
    )
}

const ENRICHMENTS_IN_SHOWN_ORDER: [(&str, &str); 7] = [
    ("review_description", "Review summaries"),
    ("object_description", "Object descriptions"),
    ("image_embedding", "Semantic search: images"),
    ("text_embedding", "Semantic search: text"),
    ("face_recognition", "Face recognition"),
    ("plate_recognition", "License plates"),
    ("yolov9_plate_detection", "License plate detection"),
];

fn enrichment_speeds(stats: &Value) -> impl Iterator<Item = (&str, f64)> {
    object(&stats["embeddings"])
        .into_iter()
        .flatten()
        .filter_map(|(key, v)| Some((key.strip_suffix("_speed")?, number(v)?)))
        .filter(|(_, speed)| *speed > 0.0)
}

fn took(ms: Option<f64>) -> String {
    match ms {
        None => "—".to_owned(),
        Some(ms) if ms < 999.5 => format!("{ms:.0} ms"),
        Some(ms) => format!("{:.1} s", ms / 1000.0),
    }
}

pub fn enrichments(stats: &Value, history: &History) -> Vec<Value> {
    let Some(all) = object(&stats["embeddings"]) else {
        return Vec::new();
    };
    let place = |key: &str| {
        ENRICHMENTS_IN_SHOWN_ORDER
            .iter()
            .position(|(k, _)| *k == key)
    };
    let mut keys: Vec<&str> = all
        .keys()
        .filter_map(|k| k.strip_suffix("_speed"))
        .collect();
    keys.sort_by_key(|k| (place(k).unwrap_or(ENRICHMENTS_IN_SHOWN_ORDER.len()), *k));
    keys.into_iter()
        .map(|key| {
            let name = match (place(key), key.strip_suffix("_classification")) {
                (Some(i), _) => ENRICHMENTS_IN_SHOWN_ORDER[i].1.to_owned(),
                (None, Some(model)) => {
                    format!("Classification: {}", crate::frigate::title_words(model))
                }
                (None, None) => crate::frigate::label_name(key),
            };
            let series = format!("enrichment:{key}");
            let speeds: Vec<f64> = history.known(&series).collect();
            let rate = all
                .get(&format!("{key}_events_per_second"))
                .or_else(|| all.get(key))
                .and_then(number);
            json!({
                "name": name,
                "series": series,
                "speed": took(number(&all[&format!("{key}_speed")]).filter(|s| *s > 0.0)),
                "average": took(mean(speeds.iter().copied())),
                "peak": took(speeds.iter().copied().reduce(f64::max)),
                "rate": or_minus_one(rate),
            })
        })
        .collect()
}

pub fn processes(stats: &Value, cameras: &Cameras) -> Vec<Value> {
    let mut found: BTreeMap<String, (String, &str)> = BTreeMap::new();
    let mut add = |pid: &Value, name: String, kind| {
        let pid = match pid {
            Value::Number(n) => n.to_string(),
            Value::String(s) if !s.is_empty() => s.clone(),
            _ => return,
        };
        found.entry(pid).or_insert((name, kind));
    };
    for (name, d) in object(&stats["detectors"]).into_iter().flatten() {
        add(&d["pid"], format!("Detector · {name}"), "detector");
    }
    for (id, c) in object(&stats["cameras"]).into_iter().flatten() {
        let camera = cameras.name(id);
        for (key, what) in [
            ("ffmpeg_pid", "FFmpeg"),
            ("capture_pid", "Frame capture"),
            ("pid", "Camera processing"),
        ] {
            add(&c[key], format!("{what} · {camera}"), "camera");
        }
    }
    for (name, p) in object(&stats["processes"]).into_iter().flatten() {
        let name = match name.as_str() {
            "go2rtc" => name.clone(),
            "embeddings" => "Enrichments".to_owned(),
            "output" => "Live output".to_owned(),
            "recording" => "Recording".to_owned(),
            _ => crate::frigate::label_name(name),
        };
        add(&p["pid"], name, "service");
    }
    let measured_but_maybe_not_named = object(&stats["cpu_usages"]);
    for (pid, u) in measured_but_maybe_not_named.into_iter().flatten() {
        if pid.parse::<u32>().is_err() {
            continue;
        }
        let command = u["cmdline"].as_str().unwrap_or("");
        let program = command
            .split_whitespace()
            .next()
            .and_then(|c| c.rsplit('/').next())
            .unwrap_or("");
        let name = if program.is_empty() || command.contains("frigate") {
            "Frigate"
        } else if program == "ffmpeg" {
            "FFmpeg"
        } else {
            program
        };
        add(&json!(pid), name.to_owned(), "service");
    }
    let mut rows: Vec<(f64, Value)> = found
        .into_iter()
        .filter_map(|(pid, (name, kind))| {
            let (cpu, mem) = usage_of_pid(stats, &json!(pid));
            let row = json!({"name": name, "kind": kind, "pid": pid, "cpu": or_minus_one(cpu), "mem": or_minus_one(mem)});
            let cpu_unless_ended = cpu;
            Some((cpu_unless_ended?, row))
        })
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    rows.into_iter().map(|(_, row)| row).collect()
}

pub fn disks(stats: &Value) -> Vec<Value> {
    let Some(all) = object(&stats["service"]["storage"]) else {
        return Vec::new();
    };
    all.iter()
        .filter_map(|(path, s)| {
            let total = number(&s["total"])?;
            let used = number(&s["used"]).unwrap_or(0.0);
            let free = number(&s["free"]).unwrap_or((total - used).max(0.0));
            Some(json!({
                "path": path, "total": total, "used": used, "free": free,
                "fraction": if total > 0.0 { (used / total).clamp(0.0, 1.0) } else { 0.0 },
            }))
        })
        .collect()
}

pub fn recordings_space(stats: &Value) -> Option<(f64, f64)> {
    let s = &stats["service"]["storage"][RECORD_DIR];
    Some((number(&s["free"])?, number(&s["total"])?))
}

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Cameras {
    names: BTreeMap<String, String>,
    off: BTreeSet<String>,
}

impl Cameras {
    pub fn new(config: &Value, socket_state: &Value) -> Cameras {
        let mut names = BTreeMap::new();
        let mut off = BTreeSet::new();
        if let Some(cams) = object(&config["cameras"]) {
            for (id, c) in cams {
                let name = c["friendly_name"]
                    .as_str()
                    .filter(|n| !n.is_empty())
                    .map_or_else(|| crate::frigate::title_words(id), str::to_owned);
                names.insert(id.clone(), name);
                let enabled = socket_state[id.as_str()]["config"]["enabled"]
                    .as_bool()
                    .or_else(|| c["enabled"].as_bool())
                    .unwrap_or(true);
                if !enabled {
                    off.insert(id.clone());
                }
            }
        }
        if let Some(st) = object(socket_state) {
            for (id, s) in st {
                if s["config"]["enabled"].as_bool() == Some(false) {
                    off.insert(id.clone());
                } else if s["config"]["enabled"].as_bool() == Some(true) {
                    off.remove(id);
                }
            }
        }
        Cameras { names, off }
    }

    pub fn name(&self, id: &str) -> String {
        self.names
            .get(id)
            .cloned()
            .unwrap_or_else(|| crate::frigate::title_words(id))
    }

    pub fn is_off(&self, id: &str) -> bool {
        self.off.contains(id)
    }

    pub fn id_for(&self, id_or_friendly_name: &str) -> String {
        let key = id_or_friendly_name;
        if self.names.contains_key(key) {
            return key.to_owned();
        }
        self.names
            .iter()
            .find(|(_, n)| n.as_str() == key)
            .map_or_else(|| key.to_owned(), |(id, _)| id.clone())
    }
}

pub fn camera_state(cameras: &Cameras, id: &str, c: &Value) -> &'static str {
    if cameras.is_off(id) {
        "off"
    } else if number(&c["camera_fps"]).unwrap_or(0.0) < FRIGATE_CALLS_UNUSABLE_BELOW_FPS {
        "offline"
    } else {
        "online"
    }
}

pub fn connection<'a>(cameras: &Cameras, id: &str, stats: &'a Value) -> &'a str {
    let c = &stats["cameras"][id];
    if camera_state(cameras, id, c) == "online" {
        c["connection_quality"].as_str().unwrap_or("")
    } else {
        ""
    }
}

fn quality_name(quality: &str) -> &str {
    match quality {
        "excellent" => "Excellent",
        "fair" => "Fair",
        "poor" => "Poor",
        "unusable" => "Unusable",
        other => other,
    }
}

pub fn camera_rows(
    stats: &Value,
    cameras: &Cameras,
    offline_since: &BTreeMap<String, f64>,
    now: f64,
) -> Vec<Value> {
    let Some(all) = object(&stats["cameras"]) else {
        return Vec::new();
    };
    let mut rows: Vec<Value> = all
        .iter()
        .map(|(id, c)| {
            let cpu = |pid: &str, embedded: &str| {
                let (cpu, mem) = usage_of_pid(stats, &c[pid]);
                (
                    or_minus_one(number(&c[embedded]).or(cpu)),
                    or_minus_one(mem),
                )
            };
            let (capture_cpu, capture_mem) = cpu("capture_pid", "capture_cpu");
            let (ffmpeg_cpu, ffmpeg_mem) = cpu("ffmpeg_pid", "ffmpeg_cpu");
            let (detection_cpu, detection_mem) = cpu("pid", "detect_cpu");
            let condition = camera_state(cameras, id, c);
            let quality = c["connection_quality"].as_str().unwrap_or("");
            let all_cpu: Vec<f64> = [&capture_cpu, &ffmpeg_cpu, &detection_cpu]
                .into_iter()
                .filter_map(Value::as_f64)
                .filter(|v| *v >= 0.0)
                .collect();
            let frames_come_and_go = condition == "online" && !matches!(quality, "" | "excellent");
            let audio_dbfs = number(&c["audio_dBFS"]).filter(|d| *d != 0.0);
            json!({
                "camera": id,
                "name": cameras.name(id),
                "state": condition,
                "condition": if frames_come_and_go {
                    "unstable"
                } else {
                    condition
                },
                "offlineFor": offline_since.get(id).map_or(0.0, |t| (now - t).max(0.0).round()),
                "cameraFps": or_minus_one(number(&c["camera_fps"])),
                "processFps": or_minus_one(number(&c["process_fps"])),
                "detectionFps": or_minus_one(number(&c["detection_fps"])),
                "skippedFps": or_minus_one(number(&c["skipped_fps"])),
                "expectedFps": or_minus_one(number(&c["expected_fps"])),
                "detectionEnabled": c["detection_enabled"].as_bool().unwrap_or(true),
                "quality": quality,
                "qualityName": quality_name(quality),
                "reconnects": or_minus_one(number(&c["reconnects_last_hour"])),
                "stalls": or_minus_one(number(&c["stalls_last_hour"])),
                "cpu": or_minus_one((!all_cpu.is_empty()).then(|| all_cpu.iter().sum())),
                "captureCpu": capture_cpu, "captureMem": capture_mem,
                "ffmpegCpu": ffmpeg_cpu, "ffmpegMem": ffmpeg_mem,
                "detectCpu": detection_cpu, "detectMem": detection_mem,
                "hasAudio": audio_dbfs.is_some(),
                "audio": audio_dbfs.unwrap_or(0.0),
            })
        })
        .collect();
    rows.sort_by(|a, b| {
        a["name"]
            .as_str()
            .unwrap_or("")
            .cmp(b["name"].as_str().unwrap_or(""))
    });
    rows
}

fn camera_counts(rows: &[Value]) -> (usize, usize, usize) {
    let count = |s: &str| rows.iter().filter(|r| r["state"] == s).count();
    (count("online"), count("offline"), count("off"))
}

pub fn overview(stats: &Value, rows: &[Value]) -> Value {
    let (cpu, mem) = system_usage(stats);
    let (speed, detector_temp) = detector_summary(stats);
    let (gpu, gpu_temp) = processor_summary(stats);
    let (online, offline, off) = camera_counts(rows);
    let offline_names: Vec<&str> = rows
        .iter()
        .filter(|r| r["state"] == "offline")
        .filter_map(|r| r["name"].as_str())
        .collect();
    let space = recordings_space(stats);
    let service = &stats["service"];
    let version = service["version"].as_str().unwrap_or("");
    let latest = service["latest_version"].as_str().unwrap_or("");
    let processors = processors(stats);
    json!({
        "ready": stats.is_object() && !stats.as_object().is_some_and(Map::is_empty),
        "cpu": or_minus_one(cpu),
        "mem": or_minus_one(mem),
        "detectorSpeed": or_minus_one(speed),
        "detectorTemperature": or_minus_one(detector_temp),
        "detectorCount": object(&stats["detectors"]).map_or(0, Map::len),
        "gpu": or_minus_one(gpu),
        "gpuTemperature": or_minus_one(gpu_temp),
        "hasGpu": !processors.is_empty(),
        "free": or_minus_one(space.map(|s| s.0)),
        "total": or_minus_one(space.map(|s| s.1)),
        "usedFraction": space.map_or(0.0, |(free, total)| {
            if total > 0.0 { (1.0 - free / total).clamp(0.0, 1.0) } else { 0.0 }
        }),
        "camerasOnline": online,
        "camerasOffline": offline,
        "camerasUnstable": rows.iter().filter(|r| r["condition"] == "unstable").count(),
        "camerasOff": off,
        "camerasTotal": rows.len(),
        "offlineNames": offline_names.join(", "),
        "version": version,
        "latestVersion": latest,
        "updateAvailable": !latest.is_empty() && latest != "disabled" && latest != "unknown"
            && !version.is_empty() && !version.starts_with(latest),
        "uptime": or_minus_one(number(&service["uptime"])),
        "cameraFps": or_minus_one(number(&stats["camera_fps"])),
        "detectionFps": or_minus_one(number(&stats["detection_fps"])),
        "detectors": detectors(stats),
        "processors": processors,
        "disks": disks(stats),
    })
}

pub fn storage(answer: &Value, stats: &Value, cameras: &Cameras) -> Value {
    let disk_total = recordings_space(stats).map(|s| s.1);
    let mut rows: Vec<(String, f64, f64)> = object(answer)
        .map(|all| {
            all.iter()
                .filter(|(_, v)| v.is_object())
                .map(|(key, v)| {
                    (
                        cameras.id_for(key),
                        number(&v["usage"]).unwrap_or(0.0).max(0.0),
                        number(&v["bandwidth"]).unwrap_or(0.0).max(0.0),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    rows.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let usage: f64 = rows.iter().map(|r| r.1).sum();
    let bandwidth: f64 = rows.iter().map(|r| r.2).sum();
    let hours_left_at_this_rate =
        recordings_space(stats).and_then(|(free, _)| (bandwidth > 0.0).then(|| free / bandwidth));
    let largest = rows.first().map_or(0.0, |r| r.1);
    let list: Vec<Value> = rows
        .iter()
        .map(|(id, u, b)| {
            json!({
                "camera": id,
                "name": cameras.name(id),
                "usage": u,
                "bandwidth": b,
                "share": if usage > 0.0 { u / usage } else { 0.0 },
                "ofLargest": if largest > 0.0 { u / largest } else { 0.0 },
                "ofDisk": or_minus_one(disk_total.filter(|t| *t > 0.0).map(|t| u / t)),
            })
        })
        .collect();
    json!({
        "rows": list,
        "usage": usage,
        "bandwidth": bandwidth,
        "diskTotal": or_minus_one(disk_total),
        "hoursLeft": or_minus_one(hours_left_at_this_rate),
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    pub time: f64,
    pub cpu: Option<f64>,
    pub mem: Option<f64>,
    pub detector: Option<f64>,
    pub gpu: Option<f64>,
    pub each: BTreeMap<String, f64>,
}

pub fn sample(stats: &Value) -> Option<Sample> {
    let time = snapshot_time(stats)?;
    let (cpu, mem) = system_usage(stats);
    let rows = [
        ("detector", "speed", detectors(stats)),
        ("gpu", "usage", processors(stats)),
    ];
    let each = rows
        .iter()
        .flat_map(|(kind, key, rows)| {
            rows.iter().filter_map(move |r| {
                let value = r[key].as_f64().filter(|v| *v >= 0.0)?;
                Some((format!("{kind}:{}", r["name"].as_str()?), value))
            })
        })
        .chain(number(&stats["camera_fps"]).map(|fps| ("frames".to_owned(), fps)))
        .chain(enrichment_speeds(stats).map(|(key, ms)| (format!("enrichment:{key}"), ms)))
        .collect();
    Some(Sample {
        time,
        cpu,
        mem,
        each,
        detector: detector_summary(stats).0,
        gpu: processor_summary(stats).0,
    })
}

pub const FRIGATE_SNAPSHOT_SECONDS: f64 = 15.0;

pub fn next_read(last_updated: Option<f64>, now: f64) -> std::time::Duration {
    let until_just_after_the_next = last_updated.map_or(FRIGATE_SNAPSHOT_SECONDS, |t| {
        t + FRIGATE_SNAPSHOT_SECONDS + 1.0 - now
    });
    let fresh_and_clocks_agree =
        (0.5..=FRIGATE_SNAPSHOT_SECONDS + 1.0).contains(&until_just_after_the_next);
    let wait = if fresh_and_clocks_agree {
        until_just_after_the_next
    } else {
        FRIGATE_SNAPSHOT_SECONDS
    };
    std::time::Duration::from_secs_f64(wait)
}

pub fn snapshot_time(stats: &Value) -> Option<f64> {
    number(&stats["service"]["last_updated"])
}

pub fn is_newer(new: &Value, old: &Value) -> bool {
    match (snapshot_time(new), snapshot_time(old)) {
        (Some(n), Some(o)) => n > o,
        (Some(_), None) => true,
        (None, _) => old.is_null(),
    }
}

#[derive(Default, Debug)]
pub struct History {
    samples: VecDeque<Sample>,
}

impl History {
    pub fn push(&mut self, s: Sample) -> bool {
        let already_seen = self.samples.iter().any(|o| (o.time - s.time).abs() < 1.0);
        if already_seen {
            return false;
        }
        let at = self.samples.partition_point(|o| o.time < s.time);
        let time = s.time;
        self.samples.insert(at, s);
        let newest = self.samples.back().map_or(time, |n| n.time);
        while self
            .samples
            .front()
            .is_some_and(|o| o.time < newest - HISTORY_SPAN_SECONDS)
        {
            self.samples.pop_front();
        }
        true
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    fn known<'a>(&'a self, series: &'a str) -> impl Iterator<Item = f64> + 'a {
        self.samples
            .iter()
            .filter_map(move |s| s.each.get(series).copied())
    }

    fn ticks(&self) -> Vec<Value> {
        let (Some(first), Some(last)) = (self.samples.front(), self.samples.back()) else {
            return Vec::new();
        };
        let span = last.time - first.time;
        if !(60.0..=HISTORY_SPAN_SECONDS).contains(&span) {
            return Vec::new();
        }
        let step = [60.0, 300.0, 600.0, 900.0, 1800.0]
            .into_iter()
            .find(|s| span / s <= 4.0)
            .unwrap_or(3600.0);
        let mut ticks = Vec::new();
        let mut time = (first.time / step).ceil() * step;
        while time <= last.time {
            ticks.push(json!({"time": time, "at": (time - first.time) / span}));
            time += step;
        }
        ticks
    }

    pub fn load_chart(&self, width: f64, height: f64, colors: [&str; 3]) -> String {
        let (Some(first), Some(last)) = (self.samples.front(), self.samples.back()) else {
            return String::new();
        };
        let span = last.time - first.time;
        if span <= 0.0 || !span.is_finite() || width < 2.0 || height < 2.0 {
            return String::new();
        }
        let y = |v: f64| 1.0 + (1.0 - (v / 100.0).clamp(0.0, 1.0)) * (height - 2.0);
        let x = |i: usize| {
            self.samples
                .get(i)
                .map_or(0.0, |s| (s.time - first.time) / span * width)
        };
        let [cpu, mem, grid] = colors;
        let mut body = String::new();
        for level in [0.0, 50.0, 100.0] {
            let _ = write!(
                body,
                "<path d=\"M0 {0:.1}H{width:.1}\" stroke=\"{grid}\" stroke-opacity=\"0.25\"/>",
                y(level)
            );
        }
        let series: [(Vec<Option<f64>>, &str, &str); 2] = [
            (self.samples.iter().map(|s| s.mem).collect(), mem, DASHED),
            (self.samples.iter().map(|s| s.cpu).collect(), cpu, ""),
        ];
        for (values, color, dashes) in &series {
            for run in runs_between_gaps(values, x, y) {
                body += &line(&outline(&run), color, dashes);
            }
        }
        svg_url(&svg(&body, width, height))
    }

    pub fn to_value(&self) -> Value {
        let series =
            |f: fn(&Sample) -> Option<f64>| -> Value { self.samples.iter().map(f).collect() };
        let minutes = match (self.samples.front(), self.samples.back()) {
            (Some(a), Some(b)) => ((b.time - a.time) / 60.0).round(),
            _ => 0.0,
        };
        let mut all = json!({
            "cpu": series(|s| s.cpu),
            "mem": series(|s| s.mem),
            "detector": series(|s| s.detector),
            "gpu": series(|s| s.gpu),
            "minutes": minutes,
            "count": self.samples.len(),
            "ticks": self.ticks(),
        });
        let names: BTreeSet<&String> = self.samples.iter().flat_map(|s| s.each.keys()).collect();
        for name in names {
            all[name] = self
                .samples
                .iter()
                .map(|s| s.each.get(name).copied())
                .collect();
        }
        all
    }
}

fn runs_between_gaps(
    values: &[Option<f64>],
    x: impl Fn(usize) -> f64,
    y: impl Fn(f64) -> f64,
) -> Vec<Vec<(f64, f64)>> {
    let placed: Vec<Option<(f64, f64)>> = values
        .iter()
        .enumerate()
        .map(|(i, v)| v.map(|v| (x(i), y(v))))
        .collect();
    placed
        .split(Option::is_none)
        .filter(|run| run.len() > 1)
        .map(|run| run.iter().copied().flatten().collect())
        .collect()
}

fn outline(run: &[(f64, f64)]) -> String {
    let all: Vec<String> = run.iter().map(|(x, y)| format!("{x:.1},{y:.1}")).collect();
    all.join(" ")
}

const STROKE: f64 = 1.5;
const DASHED: &str = " stroke-dasharray=\"5 3\"";

fn line(points: &str, color: &str, more: &str) -> String {
    format!(
        "<polyline points=\"{points}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{STROKE}\" stroke-linejoin=\"round\" stroke-linecap=\"round\"{more}/>"
    )
}

fn svg(body: &str, width: f64, height: f64) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.0}\" height=\"{height:.0}\" viewBox=\"0 0 {width:.1} {height:.1}\">{body}</svg>"
    )
}

fn svg_url(svg: &str) -> String {
    format!("data:image/svg+xml,{}", crate::proxy::percent_encode(svg))
}

pub fn chart_svg(
    values: &[Option<f64>],
    max_or_zero_to_fit: f64,
    width: f64,
    height: f64,
    color: &str,
) -> String {
    let points = values.iter().filter(|v| v.is_some()).count();
    if points < 2 || width < 2.0 || height < 2.0 || values.len() < 2 {
        return String::new();
    }
    let top = if max_or_zero_to_fit > 0.0 {
        max_or_zero_to_fit
    } else {
        values
            .iter()
            .flatten()
            .fold(0.0_f64, |m, v| m.max(*v))
            .max(1.0)
            * 1.25
    };
    let index = |i: usize| f64::from(u32::try_from(i).unwrap_or(u32::MAX));
    let span = index(values.len() - 1);
    let x = |i: usize| (index(i) / span) * width;
    let y = |v: f64| {
        let f = (v / top).clamp(0.0, 1.0);
        STROKE / 2.0 + (1.0 - f) * (height - STROKE)
    };
    let mut body = String::new();
    for run in runs_between_gaps(values, x, y) {
        let edge = outline(&run);
        let (first, last) = (run[0].0, run[run.len() - 1].0);
        let _ = write!(
            body,
            "<polygon points=\"{first:.1},{height:.1} {edge} {last:.1},{height:.1}\" fill=\"{color}\" fill-opacity=\"0.18\" stroke=\"none\"/>"
        );
        body += &line(&edge, color, "");
    }
    if body.is_empty() {
        return String::new();
    }
    svg(&body, width, height)
}

pub fn chart_url(values: &[Option<f64>], max: f64, width: f64, height: f64, color: &str) -> String {
    let svg = chart_svg(values, max, width, height, color);
    if svg.is_empty() {
        return String::new();
    }
    svg_url(&svg)
}

pub fn series(list: &Value) -> Vec<Option<f64>> {
    list.as_array()
        .map(|a| a.iter().map(number).collect())
        .unwrap_or_default()
}

#[derive(Default, Debug)]
pub struct Monitor {
    pub offline_since: BTreeMap<String, f64>,
    storage_low: bool,
}

impl Monitor {
    pub fn cameras(&mut self, now: f64, cameras: &[(String, bool)]) {
        self.offline_since
            .retain(|c, _| cameras.iter().any(|(id, off)| id == c && *off));
        for (camera, _) in cameras.iter().filter(|(_, off)| *off) {
            self.offline_since.entry(camera.clone()).or_insert(now);
        }
    }

    pub fn storage(&mut self, free_mib: Option<f64>, threshold_mib: f64) -> Option<f64> {
        let (free, threshold) = (free_mib?, threshold_mib);
        let recovered_above = threshold + (threshold * 0.05).max(1024.0);
        if threshold <= 0.0 {
            self.storage_low = false;
            return None;
        }
        if free < threshold {
            if !self.storage_low {
                self.storage_low = true;
                return Some(free);
            }
        } else if free > recovered_above {
            self.storage_low = false;
        }
        None
    }

    pub fn reset(&mut self) {
        *self = Monitor::default();
    }
}

pub fn offline_cameras(stats: &Value, cameras: &Cameras) -> Vec<(String, bool)> {
    object(&stats["cameras"])
        .map(|all| {
            all.iter()
                .filter_map(|(id, c)| match camera_state(cameras, id, c) {
                    "off" => None,
                    s => Some((id.clone(), s == "offline")),
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats() -> Value {
        json!({
            "cameras": {
                "front": {"camera_fps": 5.0, "process_fps": 5.0, "detection_fps": 1.2,
                          "skipped_fps": 0.0, "pid": 10, "capture_pid": 11, "ffmpeg_pid": 12,
                          "audio_dBFS": 0, "connection_quality": "excellent"},
                "back": {"camera_fps": 0.0, "process_fps": 0.0, "detection_fps": 0.0,
                         "skipped_fps": 0.0, "pid": null, "capture_pid": null, "ffmpeg_pid": 22},
                "side": {"camera_fps": 0.0},
            },
            "detectors": {
                "coral": {"inference_speed": 8.0, "pid": 30, "temperature": 51.2},
                "cpu1": {"inference_speed": 12.0, "pid": 31},
            },
            "gpu_usages": {
                "NVIDIA GeForce": {"vendor": "nvidia", "gpu": "40.5%", "mem": "20%", "enc": "1%",
                                   "dec": "12%", "temp": "61.0"},
                "intel-gpu": {"vendor": "intel", "gpu": "", "mem": "-%"},
                "jetson-gpu": {"gpu": 20, "mem": "-", "temp": "None"},
            },
            "cpu_usages": {
                "frigate.full_system": {"cpu": "23.4", "mem": "48.1"},
                "11": {"cpu": "1.5", "mem": "0.3"},
                "30": {"cpu": "6.0", "mem": "2.0"},
            },
            "service": {
                "uptime": 3600, "version": "0.18.4-abc", "latest_version": "0.18.5",
                "last_updated": 1_000,
                "storage": {
                    RECORD_DIR: {"total": 1000.0, "used": 900.0, "free": 100.0, "mount_type": "ext4"},
                    "/media/frigate/clips": {},
                    "/dev/shm": {"total": 64.0, "used": 10.0, "free": 54.0, "min_shm": 30},
                },
            },
        })
    }

    fn config() -> Value {
        json!({"cameras": {
            "front": {"friendly_name": "Front Door", "enabled": true},
            "back": {"enabled": true},
            "side": {"enabled": false},
        }})
    }

    #[test]
    fn numbers_come_in_many_shapes() {
        assert_eq!(number(&json!(12.5)), Some(12.5));
        assert_eq!(number(&json!("12.5%")), Some(12.5));
        assert_eq!(number(&json!(" 57.0 ")), Some(57.0));
        for none in [
            json!(""),
            json!("-%"),
            json!("-"),
            json!("None"),
            json!(null),
            json!({}),
        ] {
            assert_eq!(number(&none), None, "{none}");
        }
    }

    #[test]
    fn overview_reads_what_is_there() {
        let s = stats();
        let cams = Cameras::new(&config(), &json!({}));
        let rows = camera_rows(&s, &cams, &BTreeMap::new(), 0.0);
        let o = overview(&s, &rows);
        assert_eq!(o["cpu"], 23.4);
        assert_eq!(o["mem"], 48.1);
        assert_eq!(o["detectorSpeed"], 10.0);
        assert_eq!(o["detectorTemperature"], 51.2);
        assert_eq!(o["gpu"], 30.25, "of the two that report usage");
        assert_eq!(o["gpuTemperature"], 61.0);
        assert_eq!(o["free"], 100.0);
        assert_eq!(o["usedFraction"], 0.9);
        assert_eq!(
            (o["camerasOnline"].as_u64(), o["camerasOffline"].as_u64()),
            (Some(1), Some(1))
        );
        assert_eq!(o["camerasOff"], 1);
        assert_eq!(o["offlineNames"], "Back");
        assert_eq!(o["updateAvailable"], true);
        let disks_frigate_could_read = o["disks"].as_array().map(Vec::len);
        assert_eq!(disks_frigate_could_read, Some(2));
        let gpus = &o["processors"];
        assert_eq!(gpus[1]["usage"], -1.0);
        assert_eq!(gpus[2]["temperature"], -1.0);
        assert_eq!(o["detectors"][0]["cpu"], 6.0);
        assert_eq!(o["detectors"][1]["temperature"], -1.0);
    }

    #[test]
    fn missing_stats_are_absent_not_errors() {
        let o = overview(&json!({}), &[]);
        assert_eq!(o["ready"], false);
        assert_eq!(o["cpu"], -1.0);
        assert_eq!(o["gpu"], -1.0);
        assert_eq!(o["free"], -1.0);
        assert_eq!(o["hasGpu"], false);
        assert_eq!(o["updateAvailable"], false);
        assert_eq!(sample(&json!({})), None);
    }

    #[test]
    fn camera_rows_by_name_say_what_is_wrong() {
        let cams = Cameras::new(&config(), &json!({}));
        let since = BTreeMap::from([("back".to_owned(), 100.0)]);
        let rows = camera_rows(&stats(), &cams, &since, 190.0);
        let by = |id: &str| rows.iter().find(|r| r["camera"] == id).cloned().unwrap();
        assert_eq!(by("front")["state"], "online");
        assert_eq!(by("front")["name"], "Front Door");
        assert_eq!(by("front")["captureCpu"], 1.5);
        assert_eq!(by("front")["hasAudio"], false);
        assert_eq!(by("front")["quality"], "excellent");
        assert_eq!(by("front")["condition"], "online");
        assert_eq!(by("front")["cpu"], 1.5);
        assert_eq!(by("front")["stalls"], -1.0);
        assert_eq!(by("back")["state"], "offline");
        assert_eq!(by("back")["offlineFor"], 90.0);
        assert_eq!(by("back")["captureCpu"], -1.0);
        assert_eq!(by("side")["state"], "off");
        assert_eq!(rows[0]["name"], "Back");
    }

    #[test]
    fn sound_at_minus_one_dbfs_is_not_taken_for_none() {
        let mut s = stats();
        s["cameras"]["front"]["audio_dBFS"] = json!(-1.0);
        let cams = Cameras::new(&config(), &json!({}));
        let rows = camera_rows(&s, &cams, &BTreeMap::new(), 0.0);
        let front = rows.iter().find(|r| r["camera"] == "front").unwrap();
        assert_eq!(front["hasAudio"], true);
        assert_eq!(front["audio"], -1.0);
    }

    #[test]
    fn connections_are_of_cameras_that_are_online() {
        let mut s = stats();
        s["cameras"]["back"]["connection_quality"] = json!("unusable");
        s["cameras"]["side"] = json!({"camera_fps": 5.0});
        let on = Cameras::default();
        assert_eq!(connection(&on, "front", &s), "excellent");
        s["cameras"]["front"]["connection_quality"] = json!("fair");
        assert_eq!(connection(&on, "front", &s), "fair");
        assert_eq!(connection(&on, "back", &s), "", "offline");
        assert_eq!(connection(&on, "side", &s), "", "an older Frigate");
        assert_eq!(connection(&on, "gone", &s), "");
        assert_eq!(connection(&on, "front", &json!({})), "");
        let off = json!({"front": {"config": {"enabled": false}}});
        let off = Cameras::new(&Value::Null, &off);
        assert_eq!(connection(&off, "front", &s), "", "off");
    }

    #[test]
    fn a_camera_whose_frames_come_and_go_is_unstable() {
        let mut s = stats();
        s["cameras"]["front"]["connection_quality"] = json!("fair");
        s["cameras"]["front"]["stalls_last_hour"] = json!(5);
        let rows = camera_rows(
            &s,
            &Cameras::new(&config(), &json!({})),
            &BTreeMap::new(),
            0.0,
        );
        let front = rows.iter().find(|r| r["camera"] == "front").unwrap();
        assert_eq!(front["state"], "online");
        assert_eq!(front["condition"], "unstable");
        assert_eq!(front["qualityName"], "Fair");
        assert_eq!(front["stalls"], 5.0);
        assert_eq!(rows[0]["condition"], "offline", "worse than unstable");
        assert_eq!(overview(&s, &rows)["camerasUnstable"], 1);
    }

    #[test]
    fn the_event_socket_wins_over_the_config() {
        let state =
            json!({"side": {"config": {"enabled": true}}, "front": {"config": {"enabled": false}}});
        let cams = Cameras::new(&config(), &state);
        assert!(!cams.is_off("side"));
        assert!(cams.is_off("front"));
        let offline = offline_cameras(&stats(), &cams);
        assert_eq!(
            offline,
            vec![("back".to_owned(), true), ("side".to_owned(), true)]
        );
    }

    #[test]
    fn storage_by_camera_maps_friendly_names_back() {
        let cams = Cameras::new(&config(), &json!({}));
        let answer = json!({
            "Front Door": {"usage": 300.0, "bandwidth": 20.0, "usage_percent": 30.0},
            "back": {"usage": null, "bandwidth": 0},
            "stray": 3,
        });
        let s = storage(&answer, &stats(), &cams);
        let rows = s["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["camera"], "front");
        assert_eq!(rows[0]["share"], 1.0);
        assert_eq!(rows[0]["ofDisk"], 0.3);
        assert_eq!(rows[1]["usage"], 0.0);
        assert_eq!(s["usage"], 300.0);
        assert_eq!(s["hoursLeft"], 5.0);
        assert_eq!(storage(&json!({}), &json!({}), &cams)["rows"], json!([]));
    }

    #[test]
    fn history_keeps_each_sample_once_in_order_for_a_while() {
        let mut h = History::default();
        let s = |t: f64| Sample {
            time: t,
            cpu: Some(t),
            ..Sample::default()
        };
        assert!(h.push(s(100.0)));
        assert!(!h.push(s(100.4)));
        assert!(h.push(s(85.0)));
        assert_eq!(h.to_value()["cpu"], json!([85.0, 100.0]));
        assert!(h.push(s(100.0 + HISTORY_SPAN_SECONDS)));
        assert_eq!(h.len(), 2);
        assert_eq!(h.to_value()["minutes"], 180.0);
        assert_eq!(h.to_value()["gpu"], json!([null, null]));
    }

    #[test]
    fn samples_from_stats() {
        let s = sample(&stats()).unwrap();
        assert_eq!(s.time, 1000.0);
        assert_eq!(s.cpu, Some(23.4));
        assert_eq!(s.detector, Some(10.0));
    }

    #[test]
    fn each_detector_and_gpu_and_all_frames_have_their_series() {
        let mut s = stats();
        s["camera_fps"] = json!(10.0);
        let each = sample(&s).unwrap().each;
        let names: Vec<_> = each.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "detector:coral",
                "detector:cpu1",
                "frames",
                "gpu:NVIDIA GeForce",
                "gpu:jetson-gpu"
            ]
        );
    }

    #[test]
    fn enrichments_that_are_on() {
        let at = |t: f64, faces: f64, summary: f64| {
            json!({"service": {"last_updated": t}, "embeddings": {
                "face_recognition_speed": faces, "face_recognition": 0.5,
                "review_description_speed": summary, "review_description_events_per_second": 0.0,
                "text_embedding_speed": 0.0, "text_embedding": 0.0,
                "bird_feeder_classification_speed": 12.0,
                "devices": {"face": "GPU"},
            }})
        };
        let mut h = History::default();
        for s in [
            at(0.0, 0.0, 4000.0),
            at(15.0, 10.0, 5000.0),
            at(30.0, 20.0, 4900.0),
        ] {
            h.push(sample(&s).unwrap());
        }
        let rows = enrichments(&at(30.0, 20.0, 4900.0), &h);
        let names: Vec<_> = rows.iter().filter_map(|r| r["name"].as_str()).collect();
        assert_eq!(
            names,
            [
                "Review summaries",
                "Semantic search: text",
                "Face recognition",
                "Classification: Bird Feeder"
            ]
        );
        assert_eq!(rows[0]["speed"], "4.9 s");
        assert_eq!(rows[0]["peak"], "5.0 s");
        assert_eq!(rows[0]["rate"], 0.0);
        assert_eq!(rows[1]["speed"], "—", "not run yet");
        assert_eq!(rows[2]["average"], "15 ms");
        assert_eq!(rows[2]["rate"], 0.5);
        assert_eq!(rows[3]["rate"], -1.0);
        assert_eq!(
            h.to_value()["enrichment:face_recognition"],
            json!([null, 10.0, 20.0])
        );
        assert_eq!(enrichments(&json!({}), &h), Vec::<Value>::new());
    }

    #[test]
    fn measured_processes_by_what_they_do_busiest_first() {
        let mut s = stats();
        s["processes"] = json!({"embeddings": {"pid": 40}, "go2rtc": {"pid": 41}});
        s["cpu_usages"]["40"] = json!({"cpu": "9.5", "mem": "1.0"});
        s["cpu_usages"]["50"] = json!({"cpu": "0.1", "cmdline": "python3 -u -m frigate"});
        let rows = processes(&s, &Cameras::new(&config(), &json!({})));
        let got: Vec<_> = rows
            .iter()
            .map(|r| (r["name"].as_str().unwrap(), r["kind"].as_str().unwrap()))
            .collect();
        assert_eq!(
            got,
            [
                ("Enrichments", "service"),
                ("Detector · coral", "detector"),
                ("Frame capture · Front Door", "camera"),
                ("Frigate", "service"),
            ]
        );
        assert_eq!(rows[1]["pid"], "30");
    }

    #[test]
    fn the_load_chart_marks_round_times() {
        let mut h = History::default();
        assert_eq!(h.load_chart(100.0, 50.0, ["#1", "#2", "#3"]), "");
        for i in 0..=80_u32 {
            h.push(Sample {
                time: 1000.0 + f64::from(i) * 15.0,
                cpu: Some(20.0),
                mem: Some(50.0),
                ..Sample::default()
            });
        }
        let ticks = h.ticks();
        assert_eq!(ticks.len(), 4);
        assert_eq!(ticks[0], json!({"time": 1200.0, "at": 200.0 / 1200.0}));
        let chart = crate::proxy::percent_decode(&h.load_chart(100.0, 52.0, ["#1", "#2", "#3"]));
        assert_eq!(chart.matches("<polyline").count(), 2);
        assert!(chart.contains("0.0,26.0"), "{chart}");
        assert!(!chart.contains("NaN"));
    }

    #[test]
    fn charts_draw_lines_and_leave_gaps() {
        assert_eq!(chart_svg(&[], 100.0, 100.0, 20.0, "#000000"), "");
        assert_eq!(chart_svg(&[Some(5.0)], 100.0, 100.0, 20.0, "#000000"), "");
        assert_eq!(
            chart_svg(&[Some(5.0), None, Some(3.0)], 0.0, 100.0, 20.0, "#000000"),
            ""
        );
        let flat = chart_svg(&[Some(0.0), Some(0.0)], 0.0, 100.0, 20.0, "#3daee9");
        assert!(!flat.contains("NaN"), "{flat}");
        assert!(flat.contains("0.0,19.2 100.0,19.2"), "{flat}");
        let full = chart_svg(
            &[Some(0.0), Some(100.0), Some(50.0)],
            100.0,
            100.0,
            21.5,
            "#3daee9",
        );
        assert!(full.contains("0.0,20.8 50.0,0.8 100.0,10.8"), "{full}");
        let gap = chart_svg(
            &[Some(1.0), Some(2.0), None, Some(3.0), Some(4.0)],
            0.0,
            100.0,
            20.0,
            "#000000",
        );
        assert_eq!(gap.matches("<polyline").count(), 2);
        let url = chart_url(&[Some(1.0), Some(2.0)], 0.0, 10.0, 10.0, "#000000");
        assert!(url.starts_with("data:image/svg+xml,%3Csvg"));
        assert_eq!(
            series(&json!([1, "2%", null, "x"])),
            vec![Some(1.0), Some(2.0), None, None]
        );
    }

    #[test]
    fn follows_since_when_cameras_are_offline() {
        let mut m = Monitor::default();
        let snap = |off: bool| vec![("back".to_owned(), off), ("front".to_owned(), false)];
        m.cameras(10.0, &snap(true));
        m.cameras(25.0, &snap(true));
        assert_eq!(m.offline_since, BTreeMap::from([("back".to_owned(), 10.0)]));
        m.cameras(40.0, &snap(false));
        assert!(m.offline_since.is_empty());
    }

    #[test]
    fn a_camera_turned_off_is_no_longer_offline() {
        let mut m = Monitor::default();
        m.cameras(55.0, &[("back".to_owned(), true)]);
        let turned_off_so_left_out = [];
        m.cameras(70.0, &turned_off_so_left_out);
        assert!(m.offline_since.is_empty());
    }

    #[test]
    fn low_storage_notifies_once_until_it_recovers() {
        let mut m = Monitor::default();
        let gb = 1024.0;
        assert_eq!(m.storage(Some(50.0 * gb), 20.0 * gb), None);
        assert_eq!(m.storage(Some(19.0 * gb), 20.0 * gb), Some(19.0 * gb));
        assert_eq!(m.storage(Some(18.0 * gb), 20.0 * gb), None);
        let hovering_over_the_line = Some(20.5 * gb);
        assert_eq!(m.storage(hovering_over_the_line, 20.0 * gb), None);
        assert_eq!(m.storage(Some(19.5 * gb), 20.0 * gb), None);
        assert_eq!(m.storage(Some(22.0 * gb), 20.0 * gb), None);
        assert_eq!(m.storage(Some(19.0 * gb), 20.0 * gb), Some(19.0 * gb));
    }

    #[test]
    fn storage_is_never_low_without_a_threshold_or_a_figure() {
        let mut m = Monitor::default();
        let gb = 1024.0;
        assert_eq!(m.storage(Some(1.0), 0.0), None);
        assert_eq!(m.storage(None, 20.0 * gb), None);
    }

    #[test]
    fn reads_just_after_frigates_next_snapshot() {
        let secs = |d: std::time::Duration| d.as_secs_f64();
        let four_seconds_ago = Some(996.0);
        assert!((secs(next_read(four_seconds_ago, 1_000.0)) - 12.0).abs() < 1e-9);
        let just_now = Some(1_000.0);
        assert!((secs(next_read(just_now, 1_000.0)) - 16.0).abs() < 1e-9);
    }

    #[test]
    fn waits_the_usual_period_when_the_snapshots_time_is_no_help() {
        let unknown = None;
        let not_refreshing = Some(900.0);
        let clock_far_ahead = Some(1_100.0);
        for last_updated in [unknown, not_refreshing, clock_far_ahead] {
            let wait = next_read(last_updated, 1_000.0).as_secs_f64();
            assert!((wait - 15.0).abs() < 1e-9, "{last_updated:?}");
        }
    }

    #[test]
    fn newer_snapshots_only() {
        let at = |t: f64| json!({"service": {"last_updated": t}});
        assert!(is_newer(&at(2.0), &at(1.0)));
        assert!(!is_newer(&at(1.0), &at(1.0)));
        assert!(!is_newer(&at(1.0), &at(2.0)));
        assert!(is_newer(&at(1.0), &Value::Null));
        assert!(is_newer(&json!({}), &Value::Null));
        assert!(!is_newer(&json!({}), &at(1.0)));
    }
}
