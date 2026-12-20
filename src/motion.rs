//! Motion search (Frigate 0.18 and later): find when something moved in one
//! region of a camera's picture. Frigate runs the search as a job over the
//! recordings; Perch draws the region, starts the job, polls it, and shows
//! what it found. Saved regions ("presets") live in Perch's settings.

use crate::model::lenient;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// A region of the picture, in fractions of its width and height.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Region {
    #[serde(default, deserialize_with = "lenient")]
    pub x: f64,
    #[serde(default, deserialize_with = "lenient")]
    pub y: f64,
    #[serde(default, deserialize_with = "lenient")]
    pub w: f64,
    #[serde(default, deserialize_with = "lenient")]
    pub h: f64,
}

/// Smaller than this (a click rather than a drag) is no region.
const SMALLEST: f64 = 0.02;

fn unit(v: f64) -> f64 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(0.0, 1.0)
    }
}

impl Region {
    /// The box between two corners, either way round, kept in the picture.
    pub fn between(ax: f64, ay: f64, bx: f64, by: f64) -> Self {
        let (ax, ay, bx, by) = (unit(ax), unit(ay), unit(bx), unit(by));
        Self {
            x: ax.min(bx),
            y: ay.min(by),
            w: (ax - bx).abs(),
            h: (ay - by).abs(),
        }
    }

    /// Kept in the picture, as a preset from settings might not be.
    pub fn clamped(self) -> Self {
        let (x, y) = (unit(self.x), unit(self.y));
        Self {
            x,
            y,
            w: unit(self.w).min(1.0 - x),
            h: unit(self.h).min(1.0 - y),
        }
    }

    pub fn is_usable(&self) -> bool {
        self.w >= SMALLEST && self.h >= SMALLEST
    }

    /// The region as Frigate's polygon: its corners, clockwise.
    pub fn polygon(&self) -> Value {
        let (x2, y2) = (self.x + self.w, self.y + self.h);
        json!([[self.x, self.y], [x2, self.y], [x2, y2], [self.x, y2]])
    }
}

/// How hard to look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// How much a pixel must change to count (1-255).
    pub threshold: i32,
    /// How much of the region must change, in percent (0.1-100).
    pub min_area: f64,
    /// At most this many moments (1-200).
    pub max_results: i32,
}

/// The body of `POST /api/{camera}/search/motion`, inside Frigate's limits.
pub fn request_body(start: f64, end: f64, region: &Region, s: &Settings) -> Value {
    json!({
        "start_time": start,
        "end_time": end,
        "polygon_points": region.polygon(),
        "threshold": s.threshold.clamp(1, 255),
        "min_area": if s.min_area.is_nan() { 5.0 } else { s.min_area.clamp(0.1, 100.0) },
        "max_results": s.max_results.clamp(1, 200),
        "parallel": false,
    })
}

#[derive(Deserialize, Default, Debug, Clone, PartialEq)]
pub struct Hit {
    #[serde(default, deserialize_with = "lenient")]
    pub timestamp: f64,
    #[serde(default, deserialize_with = "lenient")]
    pub change_percentage: f64,
}

/// `GET /api/{camera}/search/motion/{job_id}`, with Frigate's names.
#[allow(clippy::struct_field_names)]
#[derive(Deserialize, Default, Debug, Clone, PartialEq)]
pub struct Status {
    /// "queued", "running", "success", "failed" or "cancelled".
    #[serde(default, deserialize_with = "lenient")]
    pub status: String,
    #[serde(default, deserialize_with = "lenient")]
    pub results: Option<Vec<Hit>>,
    /// 0 to 1.
    #[serde(default, deserialize_with = "lenient")]
    pub progress: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub scanning_timestamp: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub message: String,
    #[serde(default, deserialize_with = "lenient")]
    pub error_message: Option<String>,
}

impl Status {
    pub fn finished(&self) -> bool {
        matches!(self.status.as_str(), "success" | "failed" | "cancelled")
    }

    /// Why it failed, for showing; "" if it did not.
    pub fn failure(&self) -> String {
        if self.status != "failed" {
            return String::new();
        }
        self.error_message
            .clone()
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| {
                if self.message.is_empty() {
                    "The search failed.".to_owned()
                } else {
                    self.message.clone()
                }
            })
    }
}

/// The moments found, in time order, as rows for QML: `time`, `change` (the
/// percentage of the region that changed), and `thumb`, the recording's
/// picture at that moment.
pub fn rows(camera: &str, hits: &[Hit]) -> Vec<Value> {
    let mut hits: Vec<&Hit> = hits.iter().filter(|h| h.timestamp > 0.0).collect();
    hits.sort_by(|a, b| a.timestamp.total_cmp(&b.timestamp));
    hits.into_iter()
        .map(|h| {
            json!({
                "time": h.timestamp,
                "change": (h.change_percentage * 10.0).round() / 10.0,
                "thumb": format!(
                    "/api/{}/recordings/{:.3}/snapshot.jpg?height=270",
                    crate::frigate::encode(camera),
                    h.timestamp
                ),
            })
        })
        .collect()
}

/// A saved region of a camera.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    #[serde(default, deserialize_with = "lenient")]
    pub name: String,
    #[serde(default, deserialize_with = "lenient")]
    pub camera: String,
    #[serde(default, deserialize_with = "lenient")]
    pub region: Region,
}

/// Presets from the setting's JSON; anything unusable is left out.
pub fn presets(json: &str) -> Vec<Preset> {
    serde_json::from_str::<Value>(json)
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .map(crate::model::from_value::<Preset>)
        .map(|p| Preset {
            region: p.region.clamped(),
            ..p
        })
        .filter(|p| !p.name.trim().is_empty() && !p.camera.is_empty() && p.region.is_usable())
        .collect()
}

fn to_json(list: &[Preset]) -> String {
    serde_json::to_string(list).unwrap_or_else(|_| "[]".to_owned())
}

/// The setting with `preset` saved, replacing one of the same name on the
/// same camera.
pub fn with_preset(json: &str, preset: Preset) -> String {
    let mut list = presets(json);
    let preset = Preset {
        name: preset.name.trim().to_owned(),
        region: preset.region.clamped(),
        ..preset
    };
    if preset.name.is_empty() || preset.camera.is_empty() || !preset.region.is_usable() {
        return to_json(&list);
    }
    match list
        .iter_mut()
        .find(|p| p.camera == preset.camera && p.name == preset.name)
    {
        Some(p) => *p = preset,
        None => list.push(preset),
    }
    to_json(&list)
}

/// The setting without the preset at `index` (of `presets`).
pub fn without_preset(json: &str, index: i32) -> String {
    let mut list = presets(json);
    if let Ok(i) = usize::try_from(index) {
        if i < list.len() {
            list.remove(i);
        }
    }
    to_json(&list)
}

/// Rows for QML: every preset, or those of `camera`, with `key` (its index
/// in the setting), `name`, `camera` and the region (`rx`, `ry`, `rw`, `rh`:
/// an item's `x` and `y` are its own).
pub fn preset_rows(json: &str, camera: &str) -> Vec<Value> {
    presets(json)
        .into_iter()
        .enumerate()
        .filter(|(_, p)| camera.is_empty() || p.camera == camera)
        .map(|(i, p)| {
            json!({
                "key": i, "name": p.name, "camera": p.camera,
                "rx": p.region.x, "ry": p.region.y, "rw": p.region.w, "rh": p.region.h,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_from_a_drag() {
        let r = Region::between(0.8, 0.9, 0.2, 0.1);
        assert!((r.x - 0.2).abs() < 1e-9 && (r.y - 0.1).abs() < 1e-9);
        assert!((r.w - 0.6).abs() < 1e-9 && (r.h - 0.8).abs() < 1e-9);
        // Dragged out of the picture: kept in it.
        let r = Region::between(-0.5, 0.5, 1.5, f64::NAN);
        assert_eq!((r.x, r.y, r.w, r.h), (0.0, 0.0, 1.0, 0.5));
        assert!(!Region::between(0.5, 0.5, 0.51, 0.9).is_usable());
        let c = Region {
            x: 0.9,
            y: 0.5,
            w: 0.5,
            h: 2.0,
        }
        .clamped();
        assert!((c.w - 0.1).abs() < 1e-9 && (c.h - 0.5).abs() < 1e-9);
    }

    #[test]
    fn the_request_is_frigates() {
        let r = Region {
            x: 0.25,
            y: 0.5,
            w: 0.5,
            h: 0.25,
        };
        let s = Settings {
            threshold: 900,
            min_area: 0.0,
            max_results: 25,
        };
        let body = request_body(100.0, 200.0, &r, &s);
        assert_eq!(
            body["polygon_points"],
            json!([[0.25, 0.5], [0.75, 0.5], [0.75, 0.75], [0.25, 0.75]])
        );
        assert_eq!(body["threshold"], 255);
        assert_eq!(body["min_area"], 0.1);
        assert_eq!(body["max_results"], 25);
        assert_eq!(body["start_time"], 100.0);
    }

    #[test]
    fn job_status() {
        let s: Status = crate::model::from_value(&json!({
            "success": true, "status": "running", "message": "Job processing",
            "results": [{"timestamp": 30.0, "change_percentage": 12.345}, {"timestamp": 10.0, "change_percentage": 50.0}],
            "progress": 0.5, "scanning_timestamp": 25.0,
        }));
        assert!(!s.finished());
        assert_eq!(s.progress, Some(0.5));
        let r = rows("front door", s.results.as_deref().unwrap_or_default());
        assert_eq!(r[0]["time"], 10.0);
        assert_eq!(r[1]["change"], 12.3);
        assert_eq!(
            r[0]["thumb"],
            "/api/front%20door/recordings/10.000/snapshot.jpg?height=270"
        );
        let failed: Status = crate::model::from_value(&json!({
            "success": false, "status": "failed", "message": "Search failed", "error_message": null,
        }));
        assert!(failed.finished());
        assert_eq!(failed.failure(), "Search failed");
        let done: Status = crate::model::from_value(&json!({"status": "success", "results": null}));
        assert!(done.finished() && done.failure().is_empty() && done.results.is_none());
    }

    #[test]
    fn presets_round_trip() {
        let region = Region {
            x: 0.1,
            y: 0.2,
            w: 0.3,
            h: 0.4,
        };
        let one = with_preset(
            "",
            Preset {
                name: " Gate ".into(),
                camera: "front".into(),
                region,
            },
        );
        let two = with_preset(
            &one,
            Preset {
                name: "Path".into(),
                camera: "back".into(),
                region,
            },
        );
        // Same name and camera: replaced.
        let moved = Region { x: 0.5, ..region };
        let two = with_preset(
            &two,
            Preset {
                name: "Gate".into(),
                camera: "front".into(),
                region: moved,
            },
        );
        let list = presets(&two);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "Gate");
        assert!((list[0].region.x - 0.5).abs() < 1e-9);
        let rows = preset_rows(&two, "back");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["key"], 1);
        assert_eq!(preset_rows(&two, "").len(), 2);
        assert_eq!(presets(&without_preset(&two, 0))[0].name, "Path");
        assert_eq!(presets(&without_preset(&two, 7)).len(), 2);
        // A preset with no usable region is not saved.
        let none = with_preset(
            "[]",
            Preset {
                name: "x".into(),
                camera: "c".into(),
                region: Region::default(),
            },
        );
        assert_eq!(none, "[]");
        assert_eq!(presets("{not json"), []);
        assert_eq!(presets(r#"[1, {"name": "n"}, null]"#), []);
    }
}
