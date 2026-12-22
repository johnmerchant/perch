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

/// Each camera's picture shape, width over height, from Frigate's config
/// (what it detects on, as in `Config::aspect`).
pub fn aspects(config: &Value) -> BTreeMap<String, f64> {
    let Some(cameras) = config["cameras"].as_object() else {
        return BTreeMap::new();
    };
    cameras
        .iter()
        .filter_map(|(name, c)| {
            let size = |k: &str| c["detect"][k].as_f64().filter(|v| *v > 0.0);
            Some((name.clone(), size("width")? / size("height")?))
        })
        .collect()
}

/// The room the grid has, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    pub width: f64,
    /// What shows without scrolling.
    pub height: f64,
    /// Around each picture, inside its tile.
    pub margin: f64,
    /// A picture is no narrower than this if that can be helped.
    pub min_width: f64,
}

/// A camera to place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tile {
    /// Its picture's width over its height.
    pub aspect: f64,
    /// The user gave it more room.
    pub wide: bool,
}

impl Tile {
    /// `aspect` is 0 where Frigate doesn't say: 16:9. A shape too extreme
    /// to use well keeps some black.
    pub fn new(aspect: f64, wide: bool) -> Tile {
        let aspect = if aspect.is_finite() && aspect > 0.0 {
            aspect.clamp(0.4, 4.0)
        } else {
            16.0 / 9.0
        };
        Tile { aspect, wide }
    }

    /// How much of a row it asks for.
    fn weight(self) -> f64 {
        self.aspect * if self.wide { 2.0 } else { 1.0 }
    }
}

/// A tile's place in the grid, in pixels, its margins included.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cell {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Cell {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

/// How many rows more must gain in picture, against filling the width.
const WORTH_NARROWING: f64 = 1.25;
/// To fit without scrolling, pictures may be this much of `min_width` on
/// the whole, and the smallest (a tall one, say) this much.
const FIT_WIDTH: f64 = 2.0 / 3.0;
const FIT_SMALLEST: f64 = 0.5;

/// Places for `tiles`, in order, each in its picture's own shape so that
/// none has black borders: the tiles of a row share a height, and a row
/// fills the width. With `columns` (1 to 4) rows have that many tiles, a
/// wide one counting as two; with 0, as many as shows the pictures largest
/// without scrolling, or where they would be too small, with it.
pub fn layout(tiles: &[Tile], columns: i32, room: Room) -> Vec<Cell> {
    if tiles.is_empty() || !(room.width.is_finite() && room.width > 0.0) {
        return Vec::new();
    }
    if columns > 0 {
        return place(tiles, &by_columns(tiles, columns.min(4)), room, 1.0, true);
    }
    let mut best: Option<(f64, Vec<Cell>)> = None;
    let mut scrolled: Option<Vec<Cell>> = None;
    for count in 1..=tiles.len() {
        let rows = by_weight(tiles, count);
        let full = place(tiles, &rows, room, 1.0, true);
        // The most tiles a row that are still a good size.
        if scrolled.is_none() && narrowest(&full, room) >= room.min_width {
            scrolled = Some(full);
        }
        for cells in [
            place(tiles, &rows, room, fitting(tiles, &rows, room), false),
            even(tiles, &rows, room),
        ] {
            let area: f64 = cells.iter().map(|c| c.width * c.height).sum();
            let good = usual(&cells, room) >= room.min_width * FIT_WIDTH
                && narrowest(&cells, room) >= room.min_width * FIT_SMALLEST;
            let better = best
                .as_ref()
                .is_none_or(|(most, _)| area > most * WORTH_NARROWING);
            if good && better {
                best = Some((area, cells));
            }
        }
    }
    best.map(|(_, cells)| cells)
        .or(scrolled)
        // Narrower than one tile: one a row.
        .unwrap_or_else(|| place(tiles, &by_columns(tiles, 1), room, 1.0, true))
}

/// How much of the width `rows` may take to show without scrolling, at most
/// all of it. Only pictures shrink: margins keep their size.
fn fitting(tiles: &[Tile], rows: &[usize], room: Room) -> f64 {
    let gaps = 2.0 * room.margin;
    let (mut start, mut pictures, mut margins) = (0, 0.0, 0.0);
    for &n in rows {
        let shapes: f64 = tiles[start..start + n].iter().map(|t| t.aspect).sum();
        start += n;
        pictures += room.width / shapes;
        #[allow(clippy::cast_precision_loss)]
        let beside = gaps * n as f64;
        margins += gaps - beside / shapes;
    }
    if room.height > 0.0 {
        ((room.height - margins) / pictures).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// Each picture's size, without its margins.
fn sizes(cells: &[Cell], room: Room) -> impl Iterator<Item = f64> + '_ {
    cells.iter().map(move |c| {
        let (w, h) = (c.width - 2.0 * room.margin, c.height - 2.0 * room.margin);
        w.max(0.0) * h.max(0.0)
    })
}

/// How wide a 16:9 picture of this size is.
fn as_wide(size: f64) -> f64 {
    (size * 16.0 / 9.0).sqrt()
}

/// The narrowest picture, a tall one judged as 16:9 of the same size.
fn narrowest(cells: &[Cell], room: Room) -> f64 {
    as_wide(sizes(cells, room).fold(f64::INFINITY, f64::min))
}

/// The pictures' width on the whole, judged likewise.
fn usual(cells: &[Cell], room: Room) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let count = cells.len().max(1) as f64;
    as_wide(sizes(cells, room).sum::<f64>() / count)
}

/// How many tiles go in each row of `columns`; a tile that doesn't fit at
/// the end of a row starts the next.
fn by_columns(tiles: &[Tile], columns: i32) -> Vec<usize> {
    let mut rows = Vec::new();
    let (mut count, mut used) = (0, 0);
    for tile in tiles {
        let span = if tile.wide { columns.min(2) } else { 1 };
        if count > 0 && used + span > columns {
            rows.push(count);
            (count, used) = (0, 0);
        }
        count += 1;
        used += span;
    }
    rows.push(count);
    rows
}

/// How many tiles go in each of at most `count` rows of about equal weight:
/// each tile goes in the row its middle falls in.
fn by_weight(tiles: &[Tile], count: usize) -> Vec<usize> {
    let total: f64 = tiles.iter().map(|t| t.weight()).sum();
    let mut rows = vec![0; count];
    let mut before = 0.0;
    for tile in tiles {
        let middle = before + tile.weight() / 2.0;
        before += tile.weight();
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        let row = (middle / total * count as f64 + 1e-9) as usize;
        rows[row.min(count - 1)] += 1;
    }
    rows.retain(|n| *n > 0);
    rows
}

/// The cells of `rows` (tiles in each), every row `scale` of the width and
/// centred. With `capped`, no row is taller than what shows at once, nor a
/// last one with fewer tiles than the row above it.
fn place(tiles: &[Tile], rows: &[usize], room: Room, scale: f64, capped: bool) -> Vec<Cell> {
    let mut cells = Vec::with_capacity(tiles.len());
    let gaps = 2.0 * room.margin;
    let (mut start, mut y) = (0, 0.0);
    let mut above: Option<(usize, f64)> = None;
    for &n in rows {
        let row = &tiles[start..start + n];
        start += n;
        #[allow(clippy::cast_precision_loss)]
        let margins = gaps * n as f64;
        let shapes: f64 = row.iter().map(|t| t.aspect).sum();
        let mut tall = (room.width * scale - margins).max(1.0) / shapes;
        if capped {
            if room.height > gaps {
                tall = tall.min(room.height - gaps);
            }
            if let Some((_, h)) = above.filter(|(count, _)| start == tiles.len() && n < *count) {
                tall = tall.min(h);
            }
        }
        above = Some((n, tall));
        let mut x = ((room.width - shapes * tall - margins) / 2.0).max(0.0);
        for tile in row {
            let width = tile.aspect * tall + gaps;
            cells.push(Cell {
                x,
                y,
                width,
                height: tall + gaps,
            });
            x += width;
        }
        y += tall + gaps;
    }
    cells
}

/// The cells of `rows`, all pictures as tall as each other and each row
/// centred: for shapes so unlike that filling the width makes some tiny.
fn even(tiles: &[Tile], rows: &[usize], room: Room) -> Vec<Cell> {
    let gaps = 2.0 * room.margin;
    #[allow(clippy::cast_precision_loss)]
    let mut tall = if room.height > 0.0 {
        room.height / rows.len().max(1) as f64 - gaps
    } else {
        f64::INFINITY
    };
    let mut start = 0;
    let row_shapes =
        |start: usize, n: usize| -> f64 { tiles[start..start + n].iter().map(|t| t.aspect).sum() };
    #[allow(clippy::cast_precision_loss)]
    for &n in rows {
        tall = tall.min((room.width - gaps * n as f64) / row_shapes(start, n));
        start += n;
    }
    let tall = tall.max(1.0 / room.width.max(1.0));
    let mut cells = Vec::with_capacity(tiles.len());
    let (mut start, mut y) = (0, 0.0);
    for &n in rows {
        #[allow(clippy::cast_precision_loss)]
        let taken = row_shapes(start, n) * tall + gaps * n as f64;
        let mut x = ((room.width - taken) / 2.0).max(0.0);
        for tile in &tiles[start..start + n] {
            let width = tile.aspect * tall + gaps;
            cells.push(Cell {
                x,
                y,
                width,
                height: tall + gaps,
            });
            x += width;
        }
        start += n;
        y += tall + gaps;
    }
    cells
}

/// How tall the cells are together.
pub fn height(cells: &[Cell]) -> f64 {
    cells.last().map_or(0.0, |c| c.y + c.height)
}

/// Where a tile dragged from `from` (its index in `order`) by `dx`, `dy`
/// pixels lands: the index of the tile under its centre, or the end when it
/// is past the last; None over a gap.
pub fn drop_index(cells: &[Cell], from: usize, dx: f64, dy: f64) -> Option<usize> {
    let origin = cells.get(from)?;
    let x = origin.x + origin.width / 2.0 + dx;
    let y = origin.y + origin.height / 2.0 + dy;
    if let Some(i) = cells.iter().position(|c| c.contains(x, y)) {
        return Some(i);
    }
    let last = cells.last()?;
    let past = y >= last.y + last.height || (y >= last.y && x >= last.x + last.width);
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

    /// "Person" while something goes on at the camera, or "".
    pub fn happening(&self, camera: &str, motion: &str) -> String {
        match self.0.get(camera) {
            Some(r) if r.end_time.is_none() => what(r, motion),
            _ => String::new(),
        }
    }

    /// "Person · 2 min ago", or "" when the camera has none.
    pub fn text(&self, camera: &str, now: f64, motion: &str) -> String {
        let Some(r) = self.0.get(camera) else {
            return String::new();
        };
        let what = what(r, motion);
        let when = if r.end_time.is_none() {
            "now".to_owned()
        } else {
            ago(now - r.start_time)
        };
        format!("{what} · {when}")
    }
}

fn what(r: &Review, motion: &str) -> String {
    match frigate::labels_text(r) {
        what if what.is_empty() => motion.to_owned(),
        what => what,
    }
}

/// The camera `by` places after `camera` (before it if negative), going
/// round.
pub fn neighbour<'a>(cameras: &[&'a str], camera: &str, by: i32) -> Option<&'a str> {
    let at = i64::try_from(cameras.iter().position(|c| *c == camera)?).ok()?;
    let to = (at + i64::from(by)).rem_euclid(i64::try_from(cameras.len()).ok()?);
    cameras.get(usize::try_from(to).ok()?).copied()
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

    const ROOM: Room = Room {
        width: 1600.0,
        height: 900.0,
        margin: 4.0,
        min_width: 400.0,
    };
    const HD: f64 = 16.0 / 9.0;

    fn tiles(shapes: &[f64]) -> Vec<Tile> {
        shapes.iter().map(|a| Tile::new(*a, false)).collect()
    }

    /// Tiles in each row.
    fn rows(cells: &[Cell]) -> Vec<usize> {
        cells
            .chunk_by(|a, b| close(a.y, b.y))
            .map(<[Cell]>::len)
            .collect()
    }

    /// Every picture has its camera's shape, inside the width, in order.
    fn check(tiles: &[Tile], cells: &[Cell], room: Room) {
        assert_eq!(tiles.len(), cells.len());
        for (t, c) in tiles.iter().zip(cells) {
            let (w, h) = (c.width - 2.0 * room.margin, c.height - 2.0 * room.margin);
            assert!(close(w / h, t.aspect), "{c:?} is not {}", t.aspect);
            assert!(c.x > -0.01 && c.x + c.width < room.width + 0.01, "{c:?}");
        }
        for pair in cells.windows(2) {
            let next = pair[1];
            assert!(next.y > pair[0].y || close(next.x, pair[0].x + pair[0].width));
        }
    }

    #[test]
    fn tiles_have_their_cameras_shape() {
        let mixed = tiles(&[HD, 4.0 / 3.0, 32.0 / 9.0, 0.5625, HD, 1.0, HD]);
        for n in 1..=mixed.len() {
            for columns in 0..=4 {
                for (width, height) in [(1600.0, 900.0), (700.0, 1200.0), (300.0, 200.0)] {
                    let room = Room {
                        width,
                        height,
                        ..ROOM
                    };
                    check(&mixed[..n], &layout(&mixed[..n], columns, room), room);
                }
            }
        }
        assert_eq!(layout(&[], 0, ROOM), []);
        assert_eq!(layout(&mixed, 0, Room { width: 0.0, ..ROOM }), []);
        // What Frigate doesn't say, or can't mean.
        assert!(close(Tile::new(0.0, false).aspect, HD));
        assert!(close(Tile::new(f64::NAN, false).aspect, HD));
        assert!(close(Tile::new(100.0, false).aspect, 4.0));
    }

    #[test]
    fn automatic_shows_the_pictures_largest() {
        let rows_of = |n: usize| {
            let cells = layout(&tiles(&vec![HD; n]), 0, ROOM);
            assert!(height(&cells) < ROOM.height + 0.01, "{n} scroll");
            rows(&cells)
        };
        assert_eq!(rows_of(1), [1]);
        assert_eq!(rows_of(2), [2]);
        assert_eq!(rows_of(3), [1, 2]);
        assert_eq!(rows_of(4), [2, 2]);
        assert_eq!(rows_of(6), [3, 3]);
        assert_eq!(rows_of(9), [3, 3, 3]);
        // Too many to see at once at a good size: full width, scrolled.
        let many = layout(&tiles(&[HD; 40]), 0, ROOM);
        assert!(height(&many) > ROOM.height);
        assert!(many.iter().all(|c| c.width >= ROOM.min_width));
        // A tall window stacks them.
        let tall = Room {
            width: 700.0,
            height: 1200.0,
            ..ROOM
        };
        assert_eq!(rows(&layout(&tiles(&[HD; 3]), 0, tall)), [1, 1, 1]);
        // One tall camera doesn't make the rest scroll.
        let window = Room {
            width: 900.0,
            height: 560.0,
            ..ROOM
        };
        let mixed = layout(&tiles(&[0.75, 32.0 / 9.0, 4.0 / 3.0]), 0, window);
        assert_eq!(rows(&mixed), [2, 1]);
        assert!(height(&mixed) < window.height + 0.01);
        // A panorama gets a row to itself.
        assert_eq!(
            rows(&layout(&tiles(&[32.0 / 9.0, HD, HD]), 0, ROOM)),
            [1, 2]
        );
    }

    #[test]
    fn chosen_columns_and_wide_tiles() {
        let four = tiles(&[HD; 4]);
        let rows_for = |n| rows(&layout(&four, n, ROOM));
        assert_eq!(rows_for(1), [1, 1, 1, 1]);
        assert_eq!(rows_for(2), [2, 2]);
        assert_eq!(rows_for(3), [3, 1]);
        assert_eq!(rows_for(4), [4]);
        assert_eq!(rows_for(9), [4]);
        // One left over is no bigger than those above it.
        let cells = layout(&four, 3, ROOM);
        assert!(close(cells[3].width, cells[0].width));
        // One camera a row still fits the window.
        assert!(layout(&four, 1, ROOM)[0].height <= ROOM.height);
        // A wide one counts as two.
        let mut wide = four;
        wide[1].wide = true;
        assert_eq!(rows(&layout(&wide, 3, ROOM)), [2, 2]);
        assert_eq!(rows(&layout(&wide, 2, ROOM)), [1, 1, 2]);
        assert_eq!(rows(&layout(&wide, 1, ROOM)), [1, 1, 1, 1]);
        // And has more room when the layout is automatic.
        let mut five = tiles(&[HD; 5]);
        five[0].wide = true;
        let cells = layout(&five, 0, ROOM);
        assert!(cells[0].width > cells[4].width, "{cells:?}");
    }

    #[test]
    fn shapes_from_the_config() {
        let shapes = aspects(&json!({"cameras": {
            "a": {"detect": {"width": 1280, "height": 720}},
            "b": {"detect": {"width": 0, "height": 720}},
            "c": {}}}));
        assert_eq!(shapes.len(), 1);
        assert!(close(shapes["a"], HD));
        assert!(aspects(&json!({})).is_empty());
    }

    #[test]
    fn dragging_finds_the_tile_underneath() {
        let order = names(&["a", "b", "c", "d"]);
        let cells = layout(&tiles(&[HD; 4]), 2, ROOM);
        let (w, h) = (cells[0].width, cells[0].height);
        // Not moved: itself.
        assert_eq!(drop_index(&cells, 0, 0.0, 0.0), Some(0));
        // a one tile right: over b. Down a row: over c.
        assert_eq!(drop_index(&cells, 0, w, 0.0), Some(1));
        assert_eq!(drop_index(&cells, 0, 0.1 * w, h), Some(2));
        // Past the last: the end.
        assert_eq!(drop_index(&cells, 0, 3.0 * w, h), Some(3));
        assert_eq!(drop_index(&cells, 0, 0.0, 5.0 * h), Some(3));
        // Off to the left, above: nothing.
        assert_eq!(drop_index(&cells, 0, -3.0 * w, 0.0), None);
        assert_eq!(drop_index(&cells, 3, 0.0, -2.0 * h), None);
        assert_eq!(drop_index(&cells, 9, 0.0, 0.0), None);
        assert_eq!(moved(&order, 0, 3), names(&["b", "c", "d", "a"]));
        assert_eq!(moved(&order, 3, 0), names(&["d", "a", "b", "c"]));
        assert_eq!(moved(&order, 9, 0), order);
    }

    #[test]
    fn the_next_camera_goes_round() {
        let all = ["a", "b", "c"];
        assert_eq!(neighbour(&all, "a", 1), Some("b"));
        assert_eq!(neighbour(&all, "c", 1), Some("a"));
        assert_eq!(neighbour(&all, "a", -1), Some("c"));
        assert_eq!(neighbour(&["a"], "a", 1), Some("a"));
        assert_eq!(neighbour(&all, "gone", 1), None);
        assert_eq!(neighbour(&[], "a", 1), None);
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
        assert_eq!(a.happening("door", "Motion"), "Dog, Person");
        // The same one ending.
        assert!(a.see(&item("2", "door", 1200.0, json!(1250.0), json!([]))));
        assert_eq!(a.text("door", 1250.0, "Motion"), "Motion · just now");
        assert_eq!(a.happening("door", "Motion"), "");
        assert_eq!(a.happening("yard", "Motion"), "");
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
