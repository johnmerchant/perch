use crate::frigate;
use crate::model::{self, Review};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: String,
    pub cameras: Vec<String>,
    pub order: i64,
}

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

const UNKNOWN_ASPECT: f64 = 16.0 / 9.0;
const NARROWEST_USABLE_ASPECT: f64 = 0.4;
const WIDEST_USABLE_ASPECT: f64 = 4.0;

pub const ADJUSTMENTS: [&str; 3] = ["brightness", "contrast", "saturation"];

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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    pub width: f64,
    pub height: f64,
    pub margin: f64,
    pub min_width: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tile {
    pub aspect: f64,
    pub wide: bool,
}

impl Tile {
    pub fn new(aspect: f64, wide: bool) -> Tile {
        let aspect = if aspect.is_finite() && aspect > 0.0 {
            aspect.clamp(NARROWEST_USABLE_ASPECT, WIDEST_USABLE_ASPECT)
        } else {
            UNKNOWN_ASPECT
        };
        Tile { aspect, wide }
    }

    fn share_of_row(self) -> f64 {
        self.aspect * if self.wide { 2.0 } else { 1.0 }
    }
}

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

const FULL_WIDTH: f64 = 1.0;
const AREA_GAIN_WORTH_ANOTHER_ROW: f64 = 1.25;
const MIN_WIDTH_SHARE_ON_AVERAGE: f64 = 2.0 / 3.0;
const MIN_WIDTH_SHARE_OF_SMALLEST: f64 = 0.5;

pub fn layout(tiles: &[Tile], columns: i32, room: Room) -> Vec<Cell> {
    if tiles.is_empty() || !(room.width.is_finite() && room.width > 0.0) {
        return Vec::new();
    }
    if columns > 0 {
        return place(
            tiles,
            &rows_of_columns(tiles, columns.min(4)),
            room,
            FULL_WIDTH,
            true,
        );
    }
    let one_tile_a_row = || place(tiles, &rows_of_columns(tiles, 1), room, FULL_WIDTH, true);
    let mut best: Option<(f64, Vec<Cell>)> = None;
    let mut fewest_rows_when_scrolling: Option<Vec<Cell>> = None;
    for count in 1..=tiles.len() {
        let rows = rows_of_equal_share(tiles, count);
        let full = place(tiles, &rows, room, FULL_WIDTH, true);
        if fewest_rows_when_scrolling.is_none()
            && smallest_picture_width(&full, room) >= room.min_width
        {
            fewest_rows_when_scrolling = Some(full);
        }
        for cells in [
            place(
                tiles,
                &rows,
                room,
                width_share_without_scrolling(tiles, &rows, room),
                false,
            ),
            place_equally_tall(tiles, &rows, room),
        ] {
            let area: f64 = cells.iter().map(|c| c.width * c.height).sum();
            let good = average_picture_width(&cells, room)
                >= room.min_width * MIN_WIDTH_SHARE_ON_AVERAGE
                && smallest_picture_width(&cells, room)
                    >= room.min_width * MIN_WIDTH_SHARE_OF_SMALLEST;
            let better = best
                .as_ref()
                .is_none_or(|(most, _)| area > most * AREA_GAIN_WORTH_ANOTHER_ROW);
            if good && better {
                best = Some((area, cells));
            }
        }
    }
    best.map(|(_, cells)| cells)
        .or(fewest_rows_when_scrolling)
        .unwrap_or_else(one_tile_a_row)
}

fn width_share_without_scrolling(tiles: &[Tile], rows: &[usize], room: Room) -> f64 {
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

fn picture_areas(cells: &[Cell], room: Room) -> impl Iterator<Item = f64> + '_ {
    cells.iter().map(move |c| {
        let (w, h) = (c.width - 2.0 * room.margin, c.height - 2.0 * room.margin);
        w.max(0.0) * h.max(0.0)
    })
}

fn width_at_16_by_9(area: f64) -> f64 {
    (area * 16.0 / 9.0).sqrt()
}

fn smallest_picture_width(cells: &[Cell], room: Room) -> f64 {
    width_at_16_by_9(picture_areas(cells, room).fold(f64::INFINITY, f64::min))
}

fn average_picture_width(cells: &[Cell], room: Room) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let count = cells.len().max(1) as f64;
    width_at_16_by_9(picture_areas(cells, room).sum::<f64>() / count)
}

fn rows_of_columns(tiles: &[Tile], columns: i32) -> Vec<usize> {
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

fn rows_of_equal_share(tiles: &[Tile], count: usize) -> Vec<usize> {
    let total: f64 = tiles.iter().map(|t| t.share_of_row()).sum();
    let mut rows = vec![0; count];
    let mut before = 0.0;
    for tile in tiles {
        let middle = before + tile.share_of_row() / 2.0;
        before += tile.share_of_row();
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

fn place(tiles: &[Tile], rows: &[usize], room: Room, width_share: f64, capped: bool) -> Vec<Cell> {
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
        let mut tall = (room.width * width_share - margins).max(1.0) / shapes;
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

fn place_equally_tall(tiles: &[Tile], rows: &[usize], room: Room) -> Vec<Cell> {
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

pub fn height(cells: &[Cell]) -> f64 {
    cells.last().map_or(0.0, |c| c.y + c.height)
}

pub fn drop_index(cells: &[Cell], from: usize, dx: f64, dy: f64) -> Option<usize> {
    let origin = cells.get(from)?;
    let centre_x = origin.x + origin.width / 2.0 + dx;
    let centre_y = origin.y + origin.height / 2.0 + dy;
    if let Some(i) = cells.iter().position(|c| c.contains(centre_x, centre_y)) {
        return Some(i);
    }
    let last = cells.last()?;
    let past_the_last =
        centre_y >= last.y + last.height || (centre_y >= last.y && centre_x >= last.x + last.width);
    past_the_last.then(|| cells.len() - 1)
}

pub fn moved(order: &[String], from: usize, to: usize) -> Vec<String> {
    let mut out = order.to_vec();
    if from < out.len() {
        let item = out.remove(from);
        out.insert(to.min(out.len()), item);
    }
    out
}

#[derive(Debug, Default)]
pub struct Activity(pub BTreeMap<String, Review>);

impl Activity {
    pub fn see(&mut self, item: &Value) -> bool {
        let r: Review = model::from_value(item);
        if r.camera.is_empty() || r.id.is_empty() {
            return false;
        }
        let latest_or_same = self
            .0
            .get(&r.camera)
            .is_none_or(|old| old.id == r.id || r.start_time >= old.start_time);
        if latest_or_same {
            self.0.insert(r.camera.clone(), r);
        }
        latest_or_same
    }

    pub fn happening(&self, camera: &str, motion: &str) -> String {
        match self.0.get(camera) {
            Some(r) if r.end_time.is_none() => what(r, motion),
            _ => String::new(),
        }
    }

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

pub fn neighbour<'a>(cameras: &[&'a str], camera: &str, by: i32) -> Option<&'a str> {
    let at = i64::try_from(cameras.iter().position(|c| *c == camera)?).ok()?;
    let to = (at + i64::from(by)).rem_euclid(i64::try_from(cameras.len()).ok()?);
    cameras.get(usize::try_from(to).ok()?).copied()
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Unknown = 0,
    Online = 1,
    NoFrames = 2,
    TurnedOff = 3,
}

const FRIGATE_CALLS_OFFLINE_BELOW_FPS: f64 = 0.1;

pub fn status(stats: &Value, live: &Value, camera: &str) -> Status {
    if live[camera]["config"]["enabled"] == Value::Bool(false) {
        return Status::TurnedOff;
    }
    match stats["cameras"][camera]["camera_fps"].as_f64() {
        Some(fps) if fps >= FRIGATE_CALLS_OFFLINE_BELOW_FPS => Status::Online,
        Some(_) => Status::NoFrames,
        None => Status::Unknown,
    }
}

pub const MAX_ZOOM: f64 = 8.0;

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

    pub fn pan(&self, width: f64, height: f64) -> (f64, f64) {
        (
            width * (0.5 - self.cx * self.zoom),
            height * (0.5 - self.cy * self.zoom),
        )
    }

    pub fn zoom_at(self, factor: f64, x: f64, y: f64, width: f64, height: f64) -> View {
        if !(width > 0.0 && height > 0.0 && factor.is_finite() && factor > 0.0) {
            return View {
                zoom: self.zoom * if factor.is_finite() { factor } else { 1.0 },
                ..self
            }
            .clamped();
        }
        let (pan_x, pan_y) = self.pan(width, height);
        let picture_x = (x - pan_x) / (width * self.zoom);
        let picture_y = (y - pan_y) / (height * self.zoom);
        let zoom = (self.zoom * factor).clamp(1.0, MAX_ZOOM);
        let new_pan_x = x - picture_x * width * zoom;
        let new_pan_y = y - picture_y * height * zoom;
        View {
            zoom,
            cx: (width / 2.0 - new_pan_x) / (width * zoom),
            cy: (height / 2.0 - new_pan_y) / (height * zoom),
        }
        .clamped()
    }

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
    fn groups_sort_by_order_then_name_from_lists_or_text() {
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
    }

    #[test]
    fn an_unknown_group_shows_every_camera() {
        let cameras = names(&["a", "b", "c"]);
        let g = groups(&json!({"camera_groups": {"g": {"cameras": ["c", "a", "birdseye"]}}}));
        assert_eq!(members(&cameras, &g, "gone"), cameras);
    }

    #[test]
    fn arrangement_round_trips_with_adjustments_from_minus_one_to_one() {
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
        assert!(a.set_adjustment("b", "brightness", -7.0));
        assert!((a.adjustment("b", "brightness") + 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn saved_cameras_come_first_then_the_rest_in_frigates_order() {
        let mut a = Arrangement::default();
        a.order
            .insert(String::new(), names(&["c", "gone", "a", "c"]));
        let members = names(&["a", "b", "c", "d"]);
        assert_eq!(a.arranged("", &members), names(&["c", "a", "b", "d"]));
        assert_eq!(a.arranged("other", &members), members);
    }

    #[test]
    fn an_adjustment_back_at_zero_is_forgotten() {
        let mut a = Arrangement::default();
        assert!(a.set_adjustment("a", "contrast", 0.3));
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

    fn tiles_in_each_row(cells: &[Cell]) -> Vec<usize> {
        cells
            .chunk_by(|a, b| close(a.y, b.y))
            .map(<[Cell]>::len)
            .collect()
    }

    fn check_shapes_order_and_width(tiles: &[Tile], cells: &[Cell], room: Room) {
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
                    check_shapes_order_and_width(
                        &mixed[..n],
                        &layout(&mixed[..n], columns, room),
                        room,
                    );
                }
            }
        }
        assert_eq!(layout(&[], 0, ROOM), []);
        assert_eq!(layout(&mixed, 0, Room { width: 0.0, ..ROOM }), []);
    }

    #[test]
    fn an_unknown_shape_is_16_by_9_and_an_extreme_one_is_limited() {
        assert!(close(Tile::new(0.0, false).aspect, HD));
        assert!(close(Tile::new(f64::NAN, false).aspect, HD));
        assert!(close(Tile::new(100.0, false).aspect, 4.0));
    }

    #[test]
    fn automatic_shows_the_pictures_largest_without_scrolling() {
        let rows_of = |n: usize| {
            let cells = layout(&tiles(&vec![HD; n]), 0, ROOM);
            assert!(height(&cells) < ROOM.height + 0.01, "{n} scroll");
            tiles_in_each_row(&cells)
        };
        assert_eq!(rows_of(1), [1]);
        assert_eq!(rows_of(2), [2]);
        assert_eq!(rows_of(3), [1, 2]);
        assert_eq!(rows_of(4), [2, 2]);
        assert_eq!(rows_of(6), [3, 3]);
        assert_eq!(rows_of(9), [3, 3, 3]);
    }

    #[test]
    fn too_many_to_fit_at_a_good_size_fill_the_width_and_scroll() {
        let many = layout(&tiles(&[HD; 40]), 0, ROOM);
        assert!(height(&many) > ROOM.height);
        assert!(many.iter().all(|c| c.width >= ROOM.min_width));
    }

    #[test]
    fn a_tall_window_stacks_the_tiles() {
        let tall = Room {
            width: 700.0,
            height: 1200.0,
            ..ROOM
        };
        assert_eq!(
            tiles_in_each_row(&layout(&tiles(&[HD; 3]), 0, tall)),
            [1, 1, 1]
        );
    }

    #[test]
    fn one_tall_camera_does_not_make_the_rest_scroll() {
        let window = Room {
            width: 900.0,
            height: 560.0,
            ..ROOM
        };
        let mixed = layout(&tiles(&[0.75, 32.0 / 9.0, 4.0 / 3.0]), 0, window);
        assert_eq!(tiles_in_each_row(&mixed), [2, 1]);
        assert!(height(&mixed) < window.height + 0.01);
    }

    #[test]
    fn a_panorama_gets_a_row_to_itself() {
        assert_eq!(
            tiles_in_each_row(&layout(&tiles(&[32.0 / 9.0, HD, HD]), 0, ROOM)),
            [1, 2]
        );
    }

    #[test]
    fn rows_have_the_chosen_columns_up_to_four() {
        let four = tiles(&[HD; 4]);
        let rows_for = |n| tiles_in_each_row(&layout(&four, n, ROOM));
        assert_eq!(rows_for(1), [1, 1, 1, 1]);
        assert_eq!(rows_for(2), [2, 2]);
        assert_eq!(rows_for(3), [3, 1]);
        assert_eq!(rows_for(4), [4]);
        assert_eq!(rows_for(9), [4]);
    }

    #[test]
    fn a_shorter_last_row_is_no_taller_than_the_one_above() {
        let four = tiles(&[HD; 4]);
        let cells = layout(&four, 3, ROOM);
        assert!(close(cells[3].width, cells[0].width));
    }

    #[test]
    fn one_camera_a_row_still_fits_the_window() {
        let four = tiles(&[HD; 4]);
        assert!(layout(&four, 1, ROOM)[0].height <= ROOM.height);
    }

    #[test]
    fn a_wide_tile_counts_as_two_columns() {
        let mut wide = tiles(&[HD; 4]);
        wide[1].wide = true;
        assert_eq!(tiles_in_each_row(&layout(&wide, 3, ROOM)), [2, 2]);
        assert_eq!(tiles_in_each_row(&layout(&wide, 2, ROOM)), [1, 1, 2]);
        assert_eq!(tiles_in_each_row(&layout(&wide, 1, ROOM)), [1, 1, 1, 1]);
    }

    #[test]
    fn a_wide_tile_has_more_room_when_automatic() {
        let mut five = tiles(&[HD; 5]);
        five[0].wide = true;
        let cells = layout(&five, 0, ROOM);
        assert!(cells[0].width > cells[4].width, "{cells:?}");
    }

    #[test]
    fn aspects_are_the_width_over_height_frigate_detects_on() {
        let shapes = aspects(&json!({"cameras": {
            "a": {"detect": {"width": 1280, "height": 720}},
            "b": {"detect": {"width": 0, "height": 720}},
            "c": {}}}));
        assert_eq!(shapes.len(), 1);
        assert!(close(shapes["a"], HD));
        assert!(aspects(&json!({})).is_empty());
    }

    #[test]
    fn dragging_finds_the_tile_under_the_centre() {
        let cells = layout(&tiles(&[HD; 4]), 2, ROOM);
        let (w, h) = (cells[0].width, cells[0].height);
        assert_eq!(drop_index(&cells, 0, 0.0, 0.0), Some(0));
        assert_eq!(drop_index(&cells, 0, w, 0.0), Some(1));
        assert_eq!(drop_index(&cells, 0, 0.1 * w, h), Some(2));
    }

    #[test]
    fn a_tile_dropped_past_the_last_goes_to_the_end() {
        let cells = layout(&tiles(&[HD; 4]), 2, ROOM);
        let (w, h) = (cells[0].width, cells[0].height);
        assert_eq!(drop_index(&cells, 0, 3.0 * w, h), Some(3));
        assert_eq!(drop_index(&cells, 0, 0.0, 5.0 * h), Some(3));
    }

    #[test]
    fn a_tile_dropped_beside_or_above_the_grid_lands_nowhere() {
        let cells = layout(&tiles(&[HD; 4]), 2, ROOM);
        let (w, h) = (cells[0].width, cells[0].height);
        assert_eq!(drop_index(&cells, 0, -3.0 * w, 0.0), None);
        assert_eq!(drop_index(&cells, 3, 0.0, -2.0 * h), None);
        assert_eq!(drop_index(&cells, 9, 0.0, 0.0), None);
    }

    #[test]
    fn a_moved_item_takes_the_place_it_was_moved_to() {
        let order = names(&["a", "b", "c", "d"]);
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
    fn only_the_latest_activity_or_a_newer_copy_of_it_is_kept() {
        let mut a = Activity::default();
        let item = |id: &str, camera: &str, start: f64, end: Value, objects: Value| {
            json!({"id": id, "camera": camera, "start_time": start, "end_time": end,
                   "data": {"objects": objects}})
        };
        assert!(a.see(&item("1", "door", 1000.0, json!(1010.0), json!(["person"]))));
        assert!(!a.see(&item("0", "door", 900.0, json!(910.0), json!(["car"]))));
        assert_eq!(a.text("door", 1130.0, "Motion"), "Person · 2 min ago");
        assert!(a.see(&item(
            "2",
            "door",
            1200.0,
            Value::Null,
            json!(["dog", "person"])
        )));
        assert_eq!(a.text("door", 1230.0, "Motion"), "Dog, Person · now");
        assert_eq!(a.happening("door", "Motion"), "Dog, Person");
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
        assert_eq!(status(&stats, &live, "b"), Status::NoFrames);
        assert_eq!(status(&stats, &live, "c"), Status::TurnedOff);
        assert_eq!(status(&json!({}), &json!({}), "a"), Status::Unknown);
    }

    #[test]
    fn qml_compares_these_status_numbers() {
        assert_eq!(Status::Unknown as i32, 0);
        assert_eq!(Status::Online as i32, 1);
        assert_eq!(Status::NoFrames as i32, 2);
        assert_eq!(Status::TurnedOff as i32, 3);
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn zoom_keeps_the_point_under_the_pointer() {
        let (w, h) = (800.0, 450.0);
        let v = View::default().zoom_at(2.0, 200.0, 100.0, w, h);
        assert!(close(v.zoom, 2.0));
        let (pan_x, pan_y) = v.pan(w, h);
        assert!(close((200.0 - pan_x) / (w * 2.0), 200.0 / w));
        assert!(close((100.0 - pan_y) / (h * 2.0), 100.0 / h));
    }

    #[test]
    fn zoom_is_from_one_to_the_most_and_centred_at_one() {
        let (w, h) = (800.0, 450.0);
        let v = View::default().zoom_at(2.0, 200.0, 100.0, w, h);
        assert!(close(v.zoom_at(100.0, 0.0, 0.0, w, h).zoom, MAX_ZOOM));
        let out = v.zoom_at(0.01, 0.0, 0.0, w, h);
        assert_eq!(out, View::default());
        assert_eq!(out.pan(w, h), (0.0, 0.0));
    }

    #[test]
    fn pan_stays_inside_the_picture() {
        let (w, h) = (800.0, 450.0);
        let v = View::default().zoom_at(4.0, 400.0, 225.0, w, h);
        let left = v.dragged(10_000.0, 0.0, w, h);
        assert!(close(left.cx, 0.125));
        assert!(close(left.pan(w, h).0, 0.0));
        let right = v.dragged(-10_000.0, -10_000.0, w, h);
        assert!(close(right.pan(w, h).0, w - w * 4.0));
        assert!(close(right.pan(w, h).1, h - h * 4.0));
        assert_eq!(View::default().dragged(50.0, 50.0, w, h), View::default());
    }

    #[test]
    fn a_view_without_a_size_zooms_about_the_centre() {
        let blind = View::default().zoom_at(2.0, 10.0, 10.0, 0.0, 0.0);
        assert!(close(blind.zoom, 2.0) && close(blind.cx, 0.5));
    }

    #[test]
    fn a_view_that_is_no_number_is_the_whole_picture() {
        let nan = View {
            zoom: f64::NAN,
            cx: f64::INFINITY,
            cy: 0.5,
        };
        assert_eq!(nan.clamped(), View::default());
    }
}
