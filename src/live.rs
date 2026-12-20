//! The Live grid's rules: Frigate's camera groups, how the user arranged
//! each group (order, wide tiles, column count), where each tile goes, each
//! camera's latest activity and whether it is streaming, per-camera picture
//! adjustments, and the zoom and pan of a camera's picture. `live_object`
//! hands these to QML.

use crate::frigate;
use crate::model::{self, Review};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

// ---- Camera groups ---------------------------------------------------------

/// A camera group from Frigate's config (`camera_groups`).
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: String,
    pub cameras: Vec<String>,
    pub order: i64,
}

/// Frigate's camera groups, as its UI orders them: by `order`, then name.
/// `cameras` is a list, or one name, or names separated by commas.
pub fn groups(config: &Value) -> Vec<Group> {
    let Some(map) = config["camera_groups"].as_object() else {
        return Vec::new();
    };
    let mut out: Vec<Group> = map
        .iter()
        .map(|(name, g)| {
            let cameras = match &g["cameras"] {
                Value::Array(a) => a
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
                Value::String(s) => s
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect(),
                _ => Vec::new(),
            };
            Group {
                name: name.clone(),
                cameras,
                order: g["order"].as_i64().unwrap_or(0),
            }
        })
        .collect();
    out.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.name.cmp(&b.name)));
    out
}

/// The cameras shown for `group` ("" for all of them), in `cameras`' order
/// (Frigate's). An unknown group shows every camera.
pub fn members(cameras: &[String], groups: &[Group], group: &str) -> Vec<String> {
    match groups.iter().find(|g| g.name == group) {
        Some(g) => cameras
            .iter()
            .filter(|c| g.cameras.contains(c))
            .cloned()
            .collect(),
        None => cameras.to_vec(),
    }
}

// ---- Arrangement -----------------------------------------------------------

/// The picture adjustments a camera can have, each from -1 to 1.
pub const ADJUSTMENTS: [&str; 3] = ["brightness", "contrast", "saturation"];

/// How the user arranged the grid, kept in Perch's settings as JSON:
/// `{"order": {group: [camera]}, "wide": [camera], "picture": {camera:
/// {brightness, contrast, saturation}}}`. The "" group is all cameras.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Arrangement {
    pub order: BTreeMap<String, Vec<String>>,
    pub wide: BTreeSet<String>,
    pub picture: BTreeMap<String, BTreeMap<String, f64>>,
}

impl Arrangement {
    pub fn parse(text: &str) -> Arrangement {
        let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        let strings = |v: &Value| -> Vec<String> {
            v.as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        };
        let order = v["order"]
            .as_object()
            .map(|m| m.iter().map(|(k, v)| (k.clone(), strings(v))).collect())
            .unwrap_or_default();
        let wide = strings(&v["wide"]).into_iter().collect();
        let picture = v["picture"]
            .as_object()
            .map(|m| {
                m.iter()
                    .map(|(camera, p)| {
                        let values = ADJUSTMENTS
                            .iter()
                            .filter_map(|k| {
                                let x = p[*k].as_f64()?;
                                (x.is_finite() && x != 0.0)
                                    .then(|| ((*k).to_owned(), x.clamp(-1.0, 1.0)))
                            })
                            .collect();
                        (camera.clone(), values)
                    })
                    .filter(|(_, p): &(String, BTreeMap<String, f64>)| !p.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        Arrangement {
            order,
            wide,
            picture,
        }
    }

    pub fn to_json(&self) -> String {
        let picture: Map<String, Value> = self
            .picture
            .iter()
            .map(|(c, p)| (c.clone(), json!(p)))
            .collect();
        json!({"order": self.order, "wide": self.wide, "picture": picture}).to_string()
    }

    /// `members` in the order saved for `group`: those saved first, as
    /// saved, then the rest in Frigate's order.
    pub fn arranged(&self, group: &str, members: &[String]) -> Vec<String> {
        let saved = self.order.get(group).map(Vec::as_slice).unwrap_or_default();
        let mut seen = BTreeSet::new();
        saved
            .iter()
            .filter(|c| members.contains(c))
            .chain(members)
            .filter(|c| seen.insert(c.as_str()))
            .cloned()
            .collect()
    }

    pub fn adjustment(&self, camera: &str, kind: &str) -> f64 {
        self.picture
            .get(camera)
            .and_then(|p| p.get(kind))
            .copied()
            .unwrap_or(0.0)
    }

    /// Set one adjustment (clamped; unknown kinds ignored): true if it changed.
    pub fn set_adjustment(&mut self, camera: &str, kind: &str, value: f64) -> bool {
        if !ADJUSTMENTS.contains(&kind) || !value.is_finite() {
            return false;
        }
        let value = (value.clamp(-1.0, 1.0) * 100.0).round() / 100.0;
        if (self.adjustment(camera, kind) - value).abs() < f64::EPSILON {
            return false;
        }
        let p = self.picture.entry(camera.to_owned()).or_default();
        if value == 0.0 {
            p.remove(kind);
        } else {
            p.insert(kind.to_owned(), value);
        }
        if p.is_empty() {
            self.picture.remove(camera);
        }
        true
    }
}

/// How many columns the grid has: `chosen` (1 to 4), or with 0 as many
/// tiles at least `min_width` wide as fit in `width`.
pub fn column_count(chosen: i32, width: f64, min_width: f64) -> i32 {
    if chosen > 0 {
        return chosen.min(4);
    }
    if !(width.is_finite() && min_width.is_finite() && min_width > 0.0) {
        return 1;
    }
    #[allow(clippy::cast_possible_truncation)]
    let fit = (width / min_width).floor().clamp(1.0, 64.0) as i32;
    fit
}

/// A tile's place in the grid, in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub col: i32,
    pub row: i32,
    pub span: i32,
}

impl Cell {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= f64::from(self.col)
            && x < f64::from(self.col + self.span)
            && y >= f64::from(self.row)
            && y < f64::from(self.row + 1)
    }
}

/// Places for `order`, left to right and top to bottom, a wide camera
/// taking two columns (where there are two); one that doesn't fit at the
/// end of a row starts the next.
pub fn layout(order: &[String], wide: &BTreeSet<String>, columns: i32) -> Vec<Cell> {
    let columns = columns.max(1);
    let (mut col, mut row) = (0, 0);
    order
        .iter()
        .map(|c| {
            let span = if wide.contains(c) { columns.min(2) } else { 1 };
            if col + span > columns {
                row += 1;
                col = 0;
            }
            let cell = Cell { col, row, span };
            col += span;
            if col >= columns {
                row += 1;
                col = 0;
            }
            cell
        })
        .collect()
}

/// Rows the cells take.
pub fn rows(cells: &[Cell]) -> i32 {
    cells.iter().map(|c| c.row + 1).max().unwrap_or(0)
}

/// Where a tile dragged from `from` (its index in `order`) by `dx`, `dy`
/// cells lands: the index of the tile under its centre, or the end when it
/// is past the last; None over a gap.
pub fn drop_index(cells: &[Cell], from: usize, dx: f64, dy: f64) -> Option<usize> {
    let origin = cells.get(from)?;
    let x = f64::from(origin.col) + f64::from(origin.span) / 2.0 + dx;
    let y = f64::from(origin.row) + 0.5 + dy;
    if let Some(i) = cells.iter().position(|c| c.contains(x, y)) {
        return Some(i);
    }
    let last = cells.last()?;
    let past = y >= f64::from(last.row + 1)
        || (y >= f64::from(last.row) && x >= f64::from(last.col + last.span));
    past.then(|| cells.len() - 1)
}

/// `order` with the item at `from` moved to `to`.
pub fn moved(order: &[String], from: usize, to: usize) -> Vec<String> {
    let mut out = order.to_vec();
    if from < out.len() {
        let item = out.remove(from);
        out.insert(to.min(out.len()), item);
    }
    out
}

// ---- Activity and status ---------------------------------------------------

/// The latest review item for each camera.
#[derive(Debug, Default)]
pub struct Activity(pub BTreeMap<String, Review>);

impl Activity {
    /// Keep `item` if it is its camera's latest (or a newer copy of it).
    pub fn see(&mut self, item: &Value) -> bool {
        let r: Review = model::from_value(item);
        if r.camera.is_empty() || r.id.is_empty() {
            return false;
        }
        let newer = self
            .0
            .get(&r.camera)
            .is_none_or(|old| old.id == r.id || r.start_time >= old.start_time);
        if newer {
            self.0.insert(r.camera.clone(), r);
        }
        newer
    }

    /// "Person · 2 min ago", or "" when the camera has none.
    pub fn text(&self, camera: &str, now: f64, motion: &str) -> String {
        let Some(r) = self.0.get(camera) else {
            return String::new();
        };
        let what = frigate::labels_text(r);
        let what = if what.is_empty() {
            motion.to_owned()
        } else {
            what
        };
        let when = if r.end_time.is_none() {
            "now".to_owned()
        } else {
            ago(now - r.start_time)
        };
        format!("{what} · {when}")
    }
}

/// "just now", "5 min ago", "3 h ago", "2 d ago". In English for now, as
/// Perch's other messages from Rust.
pub fn ago(seconds: f64) -> String {
    let s = if seconds.is_finite() {
        seconds.max(0.0)
    } else {
        0.0
    };
    #[allow(clippy::cast_possible_truncation)]
    let whole = |unit: f64| (s / unit).floor() as i64;
    if s < 60.0 {
        "just now".to_owned()
    } else if s < 3600.0 {
        format!("{} min ago", whole(60.0))
    } else if s < 86_400.0 {
        format!("{} h ago", whole(3600.0))
    } else {
        format!("{} d ago", whole(86_400.0))
    }
}

/// Whether a camera streams, for the dot on its tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Not known yet (no stats).
    Unknown = 0,
    Online = 1,
    /// Frigate gets no frames from it.
    Offline = 2,
    /// Turned off in Frigate.
    Off = 3,
}

/// A camera's status from Frigate's stats (`cameras.<name>.camera_fps`,
/// below 0.1 is offline, as Frigate's own rule) and live state (`enabled`).
pub fn status(stats: &Value, live: &Value, camera: &str) -> Status {
    if live[camera]["config"]["enabled"] == Value::Bool(false) {
        return Status::Off;
    }
    match stats["cameras"][camera]["camera_fps"].as_f64() {
        Some(fps) if fps >= 0.1 => Status::Online,
        Some(_) => Status::Offline,
        None => Status::Unknown,
    }
}

// ---- Zoom and pan ----------------------------------------------------------

pub const MAX_ZOOM: f64 = 8.0;

/// A picture's zoom and pan: `zoom` from 1 to `MAX_ZOOM`, and the point of
/// the picture at the view's centre, as fractions of its width and height.
/// Shown as `picture point * zoom + pan`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub zoom: f64,
    pub cx: f64,
    pub cy: f64,
}

impl Default for View {
    fn default() -> View {
        View {
            zoom: 1.0,
            cx: 0.5,
            cy: 0.5,
        }
    }
}

impl View {
    /// The same view, zoom and centre kept within the picture.
    pub fn clamped(self) -> View {
        let zoom = if self.zoom.is_finite() {
            self.zoom.clamp(1.0, MAX_ZOOM)
        } else {
            1.0
        };
        let half = 0.5 / zoom;
        let centre = |c: f64| {
            if c.is_finite() {
                c.clamp(half, 1.0 - half)
            } else {
                0.5
            }
        };
        View {
            zoom,
            cx: centre(self.cx),
            cy: centre(self.cy),
        }
    }

    /// The pan, in pixels, for a view `width` by `height`.
    pub fn pan(&self, width: f64, height: f64) -> (f64, f64) {
        (
            width * (0.5 - self.cx * self.zoom),
            height * (0.5 - self.cy * self.zoom),
        )
    }

    /// Zoom by `factor`, keeping the picture's point under (`x`, `y`) (in
    /// pixels, in a view `width` by `height`) where it is.
    pub fn zoom_at(self, factor: f64, x: f64, y: f64, width: f64, height: f64) -> View {
        if !(width > 0.0 && height > 0.0 && factor.is_finite() && factor > 0.0) {
            return View {
                zoom: self.zoom * if factor.is_finite() { factor } else { 1.0 },
                ..self
            }
            .clamped();
        }
        let (px, py) = self.pan(width, height);
        // The picture's point under the pointer, as fractions.
        let ux = (x - px) / (width * self.zoom);
        let uy = (y - py) / (height * self.zoom);
        let zoom = (self.zoom * factor).clamp(1.0, MAX_ZOOM);
        // Keep it under the pointer: pan' = x - u * width * zoom'.
        let nx = x - ux * width * zoom;
        let ny = y - uy * height * zoom;
        View {
            zoom,
            cx: (width / 2.0 - nx) / (width * zoom),
            cy: (height / 2.0 - ny) / (height * zoom),
        }
        .clamped()
    }

    /// Drag the picture by `dx`, `dy` pixels from `self`.
    pub fn dragged(self, dx: f64, dy: f64, width: f64, height: f64) -> View {
        if !(width > 0.0 && height > 0.0) {
            return self;
        }
        View {
            cx: self.cx - dx / (width * self.zoom),
            cy: self.cy - dy / (height * self.zoom),
            ..self
        }
        .clamped()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn groups_in_frigates_order() {
        let config = json!({"camera_groups": {
            "zeta": {"cameras": ["a", "b"], "order": 1, "icon": "LuCar"},
            "alpha": {"cameras": "c", "order": 1},
            "first": {"cameras": "a, c", "order": 0},
            "broken": {"cameras": 5, "order": "x"},
        }});
        let g = groups(&config);
        let order: Vec<&str> = g.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(order, ["broken", "first", "alpha", "zeta"]);
        assert_eq!(g[1].cameras, names(&["a", "c"]));
        assert_eq!(g[2].cameras, names(&["c"]));
        assert_eq!(g[0].cameras, Vec::<String>::new());
        assert_eq!(groups(&json!({})), []);
        assert_eq!(groups(&json!({"camera_groups": []})), []);
    }

    #[test]
    fn group_members_keep_frigates_camera_order() {
        let cameras = names(&["a", "b", "c"]);
        let g = groups(&json!({"camera_groups": {"g": {"cameras": ["c", "a", "birdseye"]}}}));
        assert_eq!(members(&cameras, &g, "g"), names(&["a", "c"]));
        assert_eq!(members(&cameras, &g, ""), cameras);
        assert_eq!(members(&cameras, &g, "gone"), cameras);
    }

    #[test]
    fn arrangement_round_trips_and_fills_in() {
        let mut a = Arrangement::parse("not json");
        assert_eq!(a, Arrangement::default());
        a.order
            .insert(String::new(), names(&["c", "gone", "a", "c"]));
        a.wide.insert("b".into());
        assert!(a.set_adjustment("a", "contrast", 0.3));
        assert!(!a.set_adjustment("a", "contrast", 0.3));
        assert!(!a.set_adjustment("a", "hue", 0.3));
        assert!(a.set_adjustment("b", "brightness", 7.0));
        assert!((a.adjustment("b", "brightness") - 1.0).abs() < f64::EPSILON);
        let back = Arrangement::parse(&a.to_json());
        assert_eq!(back, a);
        // Saved first (without the gone and the repeat), then the rest.
        let members = names(&["a", "b", "c", "d"]);
        assert_eq!(a.arranged("", &members), names(&["c", "a", "b", "d"]));
        assert_eq!(a.arranged("other", &members), members);
        // Back to zero drops the camera's entry.
        assert!(a.set_adjustment("a", "contrast", 0.0));
        assert!(!a.picture.contains_key("a"));
    }

    #[test]
    fn columns() {
        assert_eq!(column_count(0, 1000.0, 300.0), 3);
        assert_eq!(column_count(0, 100.0, 300.0), 1);
        assert_eq!(column_count(0, f64::NAN, 300.0), 1);
        assert_eq!(column_count(0, 1000.0, 0.0), 1);
        assert_eq!(column_count(2, 100.0, 300.0), 2);
        assert_eq!(column_count(9, 100.0, 300.0), 4);
    }

    #[test]
    fn choosing_columns_changes_the_layout() {
        let order: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
        let wide = BTreeSet::from(["a".to_owned()]);
        let rows_for =
            |chosen: i32| rows(&layout(&order, &wide, column_count(chosen, 2000.0, 300.0)));
        // Automatic fits six columns: one row. One column: a row each.
        assert_eq!(rows_for(0), 1);
        assert_eq!(rows_for(1), 4);
        // Two: the wide tile takes a row, the others share two.
        assert_eq!(rows_for(2), 3);
        assert_eq!(rows_for(4), 2);
    }

    fn cell(col: i32, row: i32, span: i32) -> Cell {
        Cell { col, row, span }
    }

    #[test]
    fn wide_tiles_take_two_columns() {
        let order = names(&["a", "b", "c", "d"]);
        let wide: BTreeSet<String> = ["b".to_owned()].into();
        assert_eq!(
            layout(&order, &wide, 3),
            [cell(0, 0, 1), cell(1, 0, 2), cell(0, 1, 1), cell(1, 1, 1)]
        );
        // No room at the end of the row: the next one.
        assert_eq!(
            layout(&order, &wide, 2),
            [cell(0, 0, 1), cell(0, 1, 2), cell(0, 2, 1), cell(1, 2, 1)]
        );
        // One column: wide is just a tile.
        let one = layout(&order, &wide, 1);
        assert_eq!(one[1], cell(0, 1, 1));
        assert_eq!(rows(&one), 4);
        assert_eq!(rows(&layout(&order, &wide, 3)), 2);
        assert_eq!(rows(&[]), 0);
    }

    #[test]
    fn dragging_finds_the_tile_underneath() {
        let order = names(&["a", "b", "c", "d"]);
        let cells = layout(&order, &BTreeSet::new(), 3);
        // Not moved: itself.
        assert_eq!(drop_index(&cells, 0, 0.0, 0.0), Some(0));
        // a one cell right: over b.
        assert_eq!(drop_index(&cells, 0, 1.0, 0.0), Some(1));
        // a down a row: over d.
        assert_eq!(drop_index(&cells, 0, 0.1, 1.0), Some(3));
        // Past the last: the end.
        assert_eq!(drop_index(&cells, 0, 2.0, 1.0), Some(3));
        assert_eq!(drop_index(&cells, 0, 0.0, 5.0), Some(3));
        // Off to the left, above: nothing.
        assert_eq!(drop_index(&cells, 0, -3.0, 0.0), None);
        assert_eq!(drop_index(&cells, 3, 0.0, -2.0), None);
        assert_eq!(drop_index(&cells, 9, 0.0, 0.0), None);
        assert_eq!(moved(&order, 0, 3), names(&["b", "c", "d", "a"]));
        assert_eq!(moved(&order, 3, 0), names(&["d", "a", "b", "c"]));
        assert_eq!(moved(&order, 9, 0), order);
    }

    #[test]
    fn latest_activity_per_camera() {
        let mut a = Activity::default();
        let item = |id: &str, camera: &str, start: f64, end: Value, objects: Value| {
            json!({"id": id, "camera": camera, "start_time": start, "end_time": end,
                   "data": {"objects": objects}})
        };
        assert!(a.see(&item("1", "door", 1000.0, json!(1010.0), json!(["person"]))));
        // Older: kept out.
        assert!(!a.see(&item("0", "door", 900.0, json!(910.0), json!(["car"]))));
        assert_eq!(a.text("door", 1130.0, "Motion"), "Person · 2 min ago");
        // A newer one, still going.
        assert!(a.see(&item(
            "2",
            "door",
            1200.0,
            Value::Null,
            json!(["dog", "person"])
        )));
        assert_eq!(a.text("door", 1230.0, "Motion"), "Dog, Person · now");
        // The same one ending.
        assert!(a.see(&item("2", "door", 1200.0, json!(1250.0), json!([]))));
        assert_eq!(a.text("door", 1250.0, "Motion"), "Motion · just now");
        assert_eq!(a.text("yard", 1250.0, "Motion"), "");
        assert!(!a.see(&json!({"camera": "door"})));
        assert!(!a.see(&json!(null)));
    }

    #[test]
    fn relative_times() {
        assert_eq!(ago(-5.0), "just now");
        assert_eq!(ago(59.0), "just now");
        assert_eq!(ago(60.0), "1 min ago");
        assert_eq!(ago(3599.0), "59 min ago");
        assert_eq!(ago(7200.0), "2 h ago");
        assert_eq!(ago(3.0 * 86_400.0), "3 d ago");
        assert_eq!(ago(f64::NAN), "just now");
    }

    #[test]
    fn camera_status() {
        let stats = json!({"cameras": {"a": {"camera_fps": 15.0}, "b": {"camera_fps": 0.0}}});
        let live = json!({"a": {"config": {"enabled": true}}, "c": {"config": {"enabled": false}}});
        assert_eq!(status(&stats, &live, "a"), Status::Online);
        assert_eq!(status(&stats, &live, "b"), Status::Offline);
        assert_eq!(status(&stats, &live, "c"), Status::Off);
        assert_eq!(status(&json!({}), &json!({}), "a"), Status::Unknown);
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn zoom_keeps_the_point_under_the_pointer() {
        let (w, h) = (800.0, 450.0);
        let v = View::default().zoom_at(2.0, 200.0, 100.0, w, h);
        assert!(close(v.zoom, 2.0));
        // The picture point that was under (200, 100) still is.
        let (px, py) = v.pan(w, h);
        assert!(close((200.0 - px) / (w * 2.0), 200.0 / w));
        assert!(close((100.0 - py) / (h * 2.0), 100.0 / h));
        // At most 8x, at least 1x, and 1x is centred.
        assert!(close(v.zoom_at(100.0, 0.0, 0.0, w, h).zoom, MAX_ZOOM));
        let out = v.zoom_at(0.01, 0.0, 0.0, w, h);
        assert_eq!(out, View::default());
        assert_eq!(out.pan(w, h), (0.0, 0.0));
    }

    #[test]
    fn pan_stays_inside_the_picture() {
        let (w, h) = (800.0, 450.0);
        let v = View::default().zoom_at(4.0, 400.0, 225.0, w, h);
        // Dragged far right: the left edge, no further.
        let left = v.dragged(10_000.0, 0.0, w, h);
        assert!(close(left.cx, 0.125));
        assert!(close(left.pan(w, h).0, 0.0));
        let right = v.dragged(-10_000.0, -10_000.0, w, h);
        assert!(close(right.pan(w, h).0, w - w * 4.0));
        assert!(close(right.pan(w, h).1, h - h * 4.0));
        // At 1x nothing moves.
        assert_eq!(View::default().dragged(50.0, 50.0, w, h), View::default());
        // No size yet: zoom still applies, about the centre.
        let blind = View::default().zoom_at(2.0, 10.0, 10.0, 0.0, 0.0);
        assert!(close(blind.zoom, 2.0) && close(blind.cx, 0.5));
        let nan = View {
            zoom: f64::NAN,
            cx: f64::INFINITY,
            cy: 0.5,
        };
        assert_eq!(nan.clamped(), View::default());
    }
}
