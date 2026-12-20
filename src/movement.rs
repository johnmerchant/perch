//! Where tracked objects moved: Frigate's object paths, and the day's
//! objects by hour and label, worked out for the Movement view and a tracked
//! object's tracking details.
//!
//! Frigate records a path for each tracked object in its event's
//! `data.path_data`: a list of `[[x, y], frame_time]`, where (x, y) is the
//! bottom centre of the object's box as a fraction of the detect frame
//! (0..1, four decimals), and a point is only added once the object has moved
//! about 5% of the frame's diagonal (the second point is always added). Its
//! timeline (`/api/timeline?source_id=`) records the object's lifecycle:
//! `class_type` is `visible`, `entered_zone`, `stationary`, `active`,
//! `attribute`, `gone`, `heard` or `external`, and `data.box` is the box as
//! fractions `[x, y, w, h]`.
//!
//! Everything here is plain data in and out, so it is tested without Qt; the
//! QML element is `movement_object`.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// A point on a path: where (fractions of the frame) and when (Unix seconds,
/// 0 when Frigate gave none).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    pub t: f64,
}

/// A number from JSON, if it is one and finite.
fn finite(v: &Value) -> Option<f64> {
    v.as_f64().filter(|f| f.is_finite())
}

/// A path from an event's `path_data`, leniently: entries that are not
/// `[[x, y], t]` (or `[x, y, t]`, or `[x, y]`) are left out, and points are
/// kept inside the frame.
pub fn parse_path(path_data: &Value) -> Vec<Point> {
    let Value::Array(entries) = path_data else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|e| {
            let a = e.as_array()?;
            let (x, y, t) = match a.first()? {
                Value::Array(xy) => (xy.first()?, xy.get(1)?, a.get(1)),
                _ => (a.first()?, a.get(1)?, a.get(2)),
            };
            Some(Point {
                x: finite(x)?.clamp(0.0, 1.0),
                y: finite(y)?.clamp(0.0, 1.0),
                t: t.and_then(finite).unwrap_or(0.0),
            })
        })
        .collect()
}

/// How far (a fraction of the frame) an object must wander from where it
/// was first seen to count as moving. Frigate adds a point after about 5%
/// of the diagonal, so a parked car has one or two points this close.
pub const STILL: f64 = 0.04;

/// The object stayed where it was first seen (a parked car): its path never
/// strays `STILL` from its first point. With no path at all, it isn't known.
pub fn stationary(points: &[Point]) -> bool {
    let Some(first) = points.first() else {
        return false;
    };
    points
        .iter()
        .all(|p| (p.x - first.x).hypot(p.y - first.y) < STILL)
}

/// A tracked object, as far as the Movement view needs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub id: String,
    pub label: String,
    pub sub_label: String,
    pub start: f64,
    /// None while it is still being tracked.
    pub end: Option<f64>,
    pub has_clip: bool,
    pub points: Vec<Point>,
    pub stationary: bool,
}

/// One tracked object from Frigate's event JSON.
pub fn track(event: &Value) -> Track {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let points = parse_path(&event["data"]["path_data"]);
    // Frigate's sub-label is a string, or [name, score] in some answers.
    let sub_label = match &event["sub_label"] {
        Value::Array(a) => a.first().map(text).unwrap_or_default(),
        v => text(v),
    };
    Track {
        id: text(&event["id"]),
        label: text(&event["label"]),
        sub_label,
        start: finite(&event["start_time"]).unwrap_or(0.0),
        end: finite(&event["end_time"]),
        has_clip: event["has_clip"].as_bool().unwrap_or(false),
        stationary: stationary(&points),
        points,
    }
}

/// The tracked objects in a list of events, oldest first.
pub fn tracks(events: &Value) -> Vec<Track> {
    let mut list: Vec<Track> = events
        .as_array()
        .map(|a| a.iter().map(track).filter(|t| !t.id.is_empty()).collect())
        .unwrap_or_default();
    list.sort_by(|a, b| a.start.total_cmp(&b.start).then_with(|| a.id.cmp(&b.id)));
    list
}

// ---- Filters ----------------------------------------------------------------

/// What the Movement view shows of a day.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    /// The day's local midnight (Unix seconds); 0 or less for any day.
    pub day: f64,
    /// Labels left out.
    pub hidden: BTreeSet<String>,
    /// The hours shown, first and last (in either order); None for all.
    pub hours: Option<(i32, i32)>,
    /// Leave out objects that stayed put.
    pub hide_stationary: bool,
}

/// The hour of the day (0..24) something started in, counted from the day's
/// local midnight; None outside its 24 hours. (On the days the clocks
/// change, the hours after the change are counted an hour out.)
pub fn hour_of(start: f64, day: f64) -> Option<usize> {
    let h = ((start - day) / 3600.0).floor();
    if !h.is_finite() || !(0.0..24.0).contains(&h) {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(h as usize)
}

/// The hours chosen, as an inclusive range in order; None for all.
pub fn hour_range(hours: Option<(i32, i32)>) -> Option<(usize, usize)> {
    let (a, b) = hours?;
    let clamp = |h: i32| usize::try_from(h.clamp(0, 23)).unwrap_or(0);
    (a >= 0 && b >= 0).then(|| (clamp(a.min(b)), clamp(a.max(b))))
}

impl Filter {
    /// The hour the object started in; with no day, every object counts
    /// (as hour 0).
    fn in_day(&self, t: &Track) -> Option<usize> {
        if self.day > 0.0 {
            hour_of(t.start, self.day)
        } else {
            Some(0)
        }
    }
    fn in_hours(&self, t: &Track) -> bool {
        match (self.in_day(t), hour_range(self.hours)) {
            (None, _) => false,
            (Some(_), None) => true,
            (Some(h), Some((a, b))) => (a..=b).contains(&h),
        }
    }
    fn keeps_still(&self, t: &Track) -> bool {
        !(self.hide_stationary && t.stationary)
    }
    /// Shown: in the day and hours, of a label not hidden, and moving if
    /// stationary ones are left out.
    pub fn shows(&self, t: &Track) -> bool {
        self.in_hours(t) && self.keeps_still(t) && !self.hidden.contains(&t.label)
    }
}

/// The tracks shown, by index into `tracks`.
pub fn shown(tracks: &[Track], f: &Filter) -> Vec<usize> {
    (0..tracks.len()).filter(|&i| f.shows(&tracks[i])).collect()
}

/// Each label of the day's objects (in the hours chosen, hidden or not) and
/// how many: the most first, then by name.
pub fn label_counts(tracks: &[Track], f: &Filter) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for t in tracks.iter().filter(|t| f.in_hours(t) && f.keeps_still(t)) {
        *counts.entry(t.label.as_str()).or_default() += 1;
    }
    let mut list: Vec<(String, usize)> =
        counts.into_iter().map(|(l, n)| (l.to_owned(), n)).collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    list
}

/// The day's objects in each of its 24 hours, by label (whichever hours
/// are chosen: the chart is where they are chosen).
pub fn hourly(tracks: &[Track], f: &Filter) -> Vec<BTreeMap<String, usize>> {
    let mut bins = vec![BTreeMap::new(); 24];
    for t in tracks
        .iter()
        .filter(|t| f.keeps_still(t) && !f.hidden.contains(&t.label))
    {
        if let Some(h) = f.in_day(t) {
            *bins[h].entry(t.label.clone()).or_default() += 1;
        }
    }
    bins
}

/// The busiest hour and its count; the earliest of a tie. None when empty.
pub fn busiest(bins: &[BTreeMap<String, usize>]) -> Option<(usize, usize)> {
    bins.iter()
        .map(|b| b.values().sum::<usize>())
        .enumerate()
        .filter(|&(_, n)| n > 0)
        .fold(None, |best: Option<(usize, usize)>, (h, n)| match best {
            Some((_, m)) if m >= n => best,
            _ => Some((h, n)),
        })
}

// ---- Geometry ---------------------------------------------------------------

/// A number for SVG path data: one decimal is enough for pixels.
fn num(out: &mut String, v: f64) {
    let v = if v.is_finite() { v } else { 0.0 };
    let _ = write!(out, "{:.1} ", (v * 10.0).round() / 10.0 + 0.0);
}

/// Points scaled to a `w` × `h` area, with repeats dropped.
pub fn scaled(points: &[Point], w: f64, h: f64) -> Vec<(f64, f64)> {
    let (w, h) = (safe(w), safe(h));
    let mut out: Vec<(f64, f64)> = Vec::with_capacity(points.len());
    for p in points {
        let q = (p.x * w, p.y * h);
        if out.last() != Some(&q) {
            out.push(q);
        }
    }
    out
}

/// A size to draw at: finite, and not negative or absurd.
fn safe(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 100_000.0)
    } else {
        0.0
    }
}

/// A smooth line through the points as SVG path data: a Catmull-Rom spline
/// as cubic Béziers, so it passes through every point Frigate recorded.
/// Empty for fewer than two points.
pub fn smooth_svg(pts: &[(f64, f64)]) -> String {
    let mut out = String::new();
    if pts.len() < 2 {
        return out;
    }
    out.push_str("M ");
    num(&mut out, pts[0].0);
    num(&mut out, pts[0].1);
    for i in 0..pts.len() - 1 {
        let p0 = pts[i.saturating_sub(1)];
        let (p1, p2) = (pts[i], pts[i + 1]);
        let p3 = pts[(i + 2).min(pts.len() - 1)];
        out.push_str("C ");
        num(&mut out, p1.0 + (p2.0 - p0.0) / 6.0);
        num(&mut out, p1.1 + (p2.1 - p0.1) / 6.0);
        num(&mut out, p2.0 - (p3.0 - p1.0) / 6.0);
        num(&mut out, p2.1 - (p3.1 - p1.1) / 6.0);
        num(&mut out, p2.0);
        num(&mut out, p2.1);
    }
    out.truncate(out.trim_end().len());
    out
}

/// An arrowhead of `size` at the path's end, pointing the way it went, as
/// SVG path data; empty without two distinct points.
pub fn arrow_svg(pts: &[(f64, f64)], size: f64) -> String {
    let mut out = String::new();
    let [.., a, b] = pts else { return out };
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy);
    if len <= f64::EPSILON || !len.is_finite() {
        return out;
    }
    let (ux, uy) = (dx / len, dy / len);
    let size = safe(size);
    let back = (b.0 - ux * size, b.1 - uy * size);
    let across = (-uy * size * 0.6, ux * size * 0.6);
    out.push_str("M ");
    for p in [
        *b,
        (back.0 + across.0, back.1 + across.1),
        (back.0 - across.0, back.1 - across.1),
    ] {
        num(&mut out, p.0);
        num(&mut out, p.1);
        out.push_str("L ");
    }
    out.truncate(out.len() - 2);
    out.push('Z');
    out
}

/// The distance from `p` to the segment from `a` to `b`.
fn to_segment(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.0 - (a.0 + t * dx)).hypot(p.1 - (a.1 + t * dy))
}

/// Which of the paths (each a list of points) passes nearest `p`, within
/// `within`; None if none does.
pub fn nearest(paths: &[Vec<(f64, f64)>], p: (f64, f64), within: f64) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, pts) in paths.iter().enumerate() {
        let d = match pts.as_slice() {
            [] => continue,
            [only] => (p.0 - only.0).hypot(p.1 - only.1),
            _ => pts
                .windows(2)
                .map(|w| to_segment(p, w[0], w[1]))
                .fold(f64::INFINITY, f64::min),
        };
        if d <= within && best.is_none_or(|(_, b)| d < b) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

/// Where an object was at time `t`, between the points around it; its first
/// or last point outside its path's times. None without a path.
pub fn position_at(points: &[Point], t: f64) -> Option<(f64, f64)> {
    let first = points.first()?;
    if !t.is_finite() || t <= first.t {
        return Some((first.x, first.y));
    }
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t <= b.t {
            let span = b.t - a.t;
            let k = if span > 0.0 {
                ((t - a.t) / span).clamp(0.0, 1.0)
            } else {
                1.0
            };
            return Some((a.x + (b.x - a.x) * k, a.y + (b.y - a.y) * k));
        }
    }
    points.last().map(|p| (p.x, p.y))
}

/// The day's hourly bars, stacked by label in `order` (bottom first), as one
/// SVG path per label in a `w` × `h` chart scaled so `max` fills it. A small
/// gap keeps bars and stacked pieces apart.
pub fn bars_svg(bins: &[BTreeMap<String, usize>], order: &[String], w: f64, h: f64) -> Vec<String> {
    let (w, h) = (safe(w), safe(h));
    let max = bins
        .iter()
        .map(|b| b.values().sum::<usize>())
        .max()
        .unwrap_or(0);
    let mut paths = vec![String::new(); order.len()];
    if max == 0 || bins.is_empty() {
        return paths;
    }
    #[allow(clippy::cast_precision_loss)]
    let (slot, unit) = (w / bins.len() as f64, h / max as f64);
    let gap = (slot * 0.15).min(2.0);
    for (hour, bin) in bins.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x = hour as f64 * slot + gap / 2.0;
        let mut bottom = h;
        for (i, label) in order.iter().enumerate() {
            let Some(&n) = bin.get(label) else { continue };
            #[allow(clippy::cast_precision_loss)]
            let height = n as f64 * unit;
            let top = bottom - height;
            let piece = (height - 1.0).max(0.5);
            let out = &mut paths[i];
            out.push_str("M ");
            num(out, x);
            num(out, top);
            out.push_str("h ");
            num(out, slot - gap);
            out.push_str("v ");
            num(out, piece);
            out.push_str("h ");
            num(out, gap - slot);
            out.push_str("Z ");
            bottom = top;
        }
    }
    for p in &mut paths {
        p.truncate(p.trim_end().len());
    }
    paths
}

// ---- Colours ----------------------------------------------------------------

/// The categorical palette, in order: mid-tone hues that read over a camera
/// picture and on light and dark themes, checked for colour-blind contrast
/// between neighbours.
pub const PALETTE: [&str; 8] = [
    "#257de0", // blue
    "#f47230", // orange
    "#00b894", // aqua
    "#f2a600", // yellow
    "#ee7fac", // magenta
    "#008a17", // green
    "#6a4ce2", // violet
    "#ec4647", // red
];

/// Each label keeps one colour, whatever else is on screen: the common ones
/// a slot each, the rest by their name.
pub fn default_colour(label: &str) -> &'static str {
    let slot = match label {
        "person" => 0,
        "car" => 1,
        "dog" => 2,
        "package" => 3,
        "cat" => 4,
        "bird" => 5,
        "bicycle" => 6,
        "motorcycle" => 7,
        other => other
            .bytes()
            .fold(5381usize, |h, b| h.wrapping_mul(33) ^ usize::from(b)),
    };
    PALETTE[slot % PALETTE.len()]
}

/// A colour as `#rrggbb`, if it is one (`#rgb`, `#rrggbb` or `#aarrggbb`,
/// as Qt writes them).
pub fn valid_colour(c: &str) -> Option<String> {
    let hex = c.trim().strip_prefix('#')?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let rgb = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect(),
        6 => hex.to_owned(),
        8 => hex[2..].to_owned(),
        _ => return None,
    };
    Some(format!("#{}", rgb.to_ascii_lowercase()))
}

/// The colours the user chose, from the setting: `label=#rrggbb` pairs,
/// comma-separated. Odd entries are left out.
pub fn chosen_colours(setting: &str) -> BTreeMap<String, String> {
    setting
        .split(',')
        .filter_map(|pair| {
            let (label, colour) = pair.split_once('=')?;
            let label = label.trim();
            (!label.is_empty()).then_some((label.to_owned(), valid_colour(colour)?))
        })
        .collect()
}

/// A label's colour: the user's, else its own.
pub fn colour(setting: &str, label: &str) -> String {
    chosen_colours(setting)
        .remove(label)
        .unwrap_or_else(|| default_colour(label).to_owned())
}

/// The setting with `label`'s colour set, or back to its own when `colour`
/// is empty or not a colour.
pub fn with_colour(setting: &str, label: &str, colour: &str) -> String {
    let mut chosen = chosen_colours(setting);
    let label = label.trim();
    match valid_colour(colour) {
        Some(c) if !label.is_empty() && !label.contains([',', '=']) => {
            chosen.insert(label.to_owned(), c);
        }
        _ => {
            chosen.remove(label);
        }
    }
    chosen
        .iter()
        .map(|(l, c)| format!("{l}={c}"))
        .collect::<Vec<_>>()
        .join(",")
}

// ---- Lifecycle --------------------------------------------------------------

/// One entry of a tracked object's timeline.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    /// Frigate's `class_type`: `visible`, `entered_zone`, `stationary`,
    /// `active`, `attribute`, `gone`, `heard`, `external`, or another.
    pub kind: String,
    pub time: f64,
    /// Seconds into the object's clip.
    pub offset: f64,
    /// 0..1, or negative when not given.
    pub score: f64,
    /// The box's share of the frame, 0..1, or negative when not given.
    pub area: f64,
    /// The box as fractions [x, y, w, h], if given.
    pub bbox: Option<[f64; 4]>,
    /// The zones entered, comma-separated names.
    pub zones: Vec<String>,
    pub attribute: String,
}

/// A tracked object's lifecycle from `/api/timeline?source_id=`, in time
/// order, with offsets into a clip that starts at `start`.
pub fn lifecycle(timeline: &Value, start: f64) -> Vec<Step> {
    let Some(entries) = timeline.as_array() else {
        return Vec::new();
    };
    let mut steps: Vec<Step> = entries
        .iter()
        .filter(|e| e.is_object())
        .map(|e| {
            let data = &e["data"];
            let time = finite(&e["timestamp"]).unwrap_or(0.0);
            let bbox = data["box"].as_array().and_then(|b| {
                let v: Vec<f64> = b.iter().filter_map(finite).collect();
                (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
            });
            let zones = match &data["zones"] {
                Value::Array(z) => z
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
                _ => Vec::new(),
            };
            Step {
                kind: e["class_type"].as_str().unwrap_or_default().to_owned(),
                time,
                offset: if start.is_finite() {
                    (time - start).max(0.0)
                } else {
                    0.0
                },
                score: finite(&data["score"]).unwrap_or(-1.0),
                area: bbox.map_or(-1.0, |b| (b[2] * b[3]).clamp(0.0, 1.0)),
                bbox,
                zones,
                attribute: data["attribute"].as_str().unwrap_or_default().to_owned(),
            }
        })
        .collect();
    steps.sort_by(|a, b| a.time.total_cmp(&b.time));
    steps
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pt(x: f64, y: f64, t: f64) -> Point {
        Point { x, y, t }
    }

    #[test]
    fn paths_parse_as_frigate_writes_them() {
        let p = parse_path(&json!([[[0.1, 0.9], 100.5], [[0.2, 0.8], 101.0]]));
        assert_eq!(p, vec![pt(0.1, 0.9, 100.5), pt(0.2, 0.8, 101.0)]);
        // Lenient: flat triples, no time, out of frame, nonsense left out.
        let p = parse_path(&json!([
            [0.5, 0.5, 3.0],
            [0.5, 1.5],
            "x",
            [["a", 1], 2],
            [],
            null
        ]));
        assert_eq!(p, vec![pt(0.5, 0.5, 3.0), pt(0.5, 1.0, 0.0)]);
        assert_eq!(parse_path(&json!(null)), Vec::<Point>::new());
        assert_eq!(parse_path(&json!({"a": 1})), Vec::<Point>::new());
    }

    #[test]
    fn parked_objects_are_stationary() {
        assert!(!stationary(&[]));
        assert!(stationary(&[pt(0.5, 0.5, 0.0)]));
        assert!(stationary(&[pt(0.5, 0.5, 0.0), pt(0.51, 0.5, 1.0)]));
        assert!(!stationary(&[pt(0.1, 0.5, 0.0), pt(0.5, 0.5, 9.0)]));
    }

    fn ev(id: &str, label: &str, start: f64, path: &Value) -> Value {
        json!({"id": id, "label": label, "start_time": start, "end_time": start + 10.0,
               "has_clip": true, "data": {"path_data": path}})
    }

    /// A day's midnight, for tests.
    const DAY: f64 = 864_000.0;

    fn day_of_tracks() -> Vec<Track> {
        let moving = json!([[[0.1, 0.9], 0], [[0.5, 0.5], 1], [[0.9, 0.2], 2]]);
        let parked = json!([[[0.5, 0.5], 0], [[0.5, 0.51], 1]]);
        tracks(&json!([
            ev("c", "car", DAY + 3600.0 * 8.5, &parked),
            ev("a", "person", DAY + 3600.0 * 8.2, &moving),
            ev("b", "person", DAY + 3600.0 * 9.1, &moving),
            ev("d", "dog", DAY + 3600.0 * 14.0, &json!(null)),
            ev("e", "person", DAY - 5.0, &moving),     // the day before
            ev("f", "person", DAY + 86_400.0, &moving), // the day after
            {"label": "no id"},
        ]))
    }

    #[test]
    fn tracks_come_in_time_order() {
        let t = day_of_tracks();
        let ids: Vec<&str> = t.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["e", "a", "c", "b", "d", "f"]);
        assert!(t[2].stationary && !t[1].stationary && !t[4].stationary);
        assert_eq!(t[1].end, Some(DAY + 3600.0 * 8.2 + 10.0));
        let s = track(&json!({"id": "x", "sub_label": ["Bob", 0.9]}));
        assert_eq!(s.sub_label, "Bob");
    }

    #[test]
    fn filters_pick_hours_labels_and_moving_objects() {
        let t = day_of_tracks();
        let ids = |f: &Filter| -> Vec<&str> {
            shown(&t, f).into_iter().map(|i| t[i].id.as_str()).collect()
        };
        let mut f = Filter {
            day: DAY,
            ..Filter::default()
        };
        assert_eq!(ids(&f), ["a", "c", "b", "d"]);
        f.hours = Some((9, 8)); // either order
        assert_eq!(ids(&f), ["a", "c", "b"]);
        f.hide_stationary = true;
        assert_eq!(ids(&f), ["a", "b"]);
        f.hidden.insert("person".into());
        assert_eq!(ids(&f), Vec::<&str>::new());
        // Counts ignore the label filter, so a hidden label can come back.
        assert_eq!(label_counts(&t, &f), [("person".to_owned(), 2)]);
        f.hide_stationary = false;
        f.hours = None;
        let counts = label_counts(&t, &f);
        let counts: Vec<(&str, usize)> = counts.iter().map(|(l, n)| (l.as_str(), *n)).collect();
        assert_eq!(counts, [("person", 2), ("car", 1), ("dog", 1)]);
    }

    #[test]
    fn hours_bin_the_day() {
        assert_eq!(hour_of(0.0, 0.0), Some(0));
        assert_eq!(hour_of(3599.0, 0.0), Some(0));
        assert_eq!(hour_of(3600.0 * 23.5, 0.0), Some(23));
        assert_eq!(hour_of(3600.0 * 24.0, 0.0), None);
        assert_eq!(hour_of(-1.0, 0.0), None);
        assert_eq!(hour_of(3600.0 * 25.0, 0.0), None);
        assert_eq!(hour_of(f64::NAN, 0.0), None);
        assert_eq!(hour_range(Some((5, 2))), Some((2, 5)));
        assert_eq!(hour_range(Some((-1, 2))), None);
        assert_eq!(hour_range(Some((30, 30))), Some((23, 23)));

        let t = day_of_tracks();
        let mut f = Filter {
            day: DAY,
            hours: Some((14, 14)), // the chart shows every hour anyway
            ..Filter::default()
        };
        let bins = hourly(&t, &f);
        assert_eq!(bins.len(), 24);
        assert_eq!(bins[8].get("person"), Some(&1));
        assert_eq!(bins[8].get("car"), Some(&1));
        assert_eq!(busiest(&bins), Some((8, 2)));
        f.hide_stationary = true;
        f.hidden.insert("person".into());
        let bins = hourly(&t, &f);
        assert_eq!(busiest(&bins), Some((14, 1)));
        assert_eq!(busiest(&vec![BTreeMap::new(); 24]), None);
    }

    #[test]
    fn smooth_lines_pass_through_their_points() {
        assert_eq!(smooth_svg(&[]), "");
        assert_eq!(smooth_svg(&[(1.0, 2.0)]), "");
        assert_eq!(
            smooth_svg(&[(0.0, 0.0), (60.0, 0.0)]),
            "M 0.0 0.0 C 10.0 0.0 50.0 0.0 60.0 0.0"
        );
        let s = smooth_svg(&[(0.0, 0.0), (60.0, 0.0), (60.0, 60.0)]);
        assert!(s.starts_with("M 0.0 0.0 C "));
        assert!(s.ends_with(" 60.0 60.0"));
        assert_eq!(s.matches('C').count(), 2);
        // Repeats are dropped before smoothing.
        let pts = scaled(
            &[pt(0.5, 0.5, 0.0), pt(0.5, 0.5, 1.0), pt(1.0, 1.0, 2.0)],
            100.0,
            50.0,
        );
        assert_eq!(pts, [(50.0, 25.0), (100.0, 50.0)]);
        assert!(scaled(&[pt(0.5, 0.5, 0.0)], f64::NAN, f64::INFINITY)
            .iter()
            .all(|p| *p == (0.0, 0.0)));
    }

    #[test]
    fn arrows_point_the_way_it_went() {
        assert_eq!(arrow_svg(&[(0.0, 0.0)], 10.0), "");
        assert_eq!(arrow_svg(&[(5.0, 5.0), (5.0, 5.0)], 10.0), "");
        assert_eq!(
            arrow_svg(&[(0.0, 0.0), (20.0, 0.0)], 10.0),
            "M 20.0 0.0 L 10.0 6.0 L 10.0 -6.0 Z"
        );
    }

    #[test]
    fn the_nearest_path_is_found() {
        let paths = vec![
            vec![(0.0, 0.0), (100.0, 0.0)],
            vec![(0.0, 50.0), (100.0, 50.0)],
            vec![],
            vec![(50.0, 30.0)],
        ];
        assert_eq!(nearest(&paths, (50.0, 4.0), 8.0), Some(0));
        assert_eq!(nearest(&paths, (50.0, 47.0), 8.0), Some(1));
        assert_eq!(nearest(&paths, (52.0, 30.0), 8.0), Some(3));
        assert_eq!(nearest(&paths, (50.0, 20.0), 8.0), None);
        assert_eq!(nearest(&[], (0.0, 0.0), 8.0), None);
    }

    #[test]
    fn positions_follow_the_path_in_time() {
        let p = [pt(0.0, 0.0, 10.0), pt(1.0, 0.0, 20.0), pt(1.0, 1.0, 30.0)];
        assert_eq!(position_at(&p, 0.0), Some((0.0, 0.0)));
        assert_eq!(position_at(&p, 15.0), Some((0.5, 0.0)));
        assert_eq!(position_at(&p, 25.0), Some((1.0, 0.5)));
        assert_eq!(position_at(&p, 99.0), Some((1.0, 1.0)));
        assert_eq!(position_at(&[], 1.0), None);
    }

    #[test]
    fn bars_stack_by_label() {
        let mut bins = vec![BTreeMap::new(); 24];
        bins[0].insert("person".to_owned(), 2);
        bins[0].insert("car".to_owned(), 2);
        bins[1].insert("car".to_owned(), 1);
        let order = ["person".to_owned(), "car".to_owned(), "dog".to_owned()];
        let p = bars_svg(&bins, &order, 240.0, 40.0);
        assert_eq!(p.len(), 3);
        // Person at the bottom of hour 0, cars above it and in hour 1.
        assert_eq!(p[0], "M 0.8 20.0 h 8.5 v 19.0 h -8.5 Z");
        assert_eq!(
            p[1],
            "M 0.8 0.0 h 8.5 v 19.0 h -8.5 Z M 10.8 30.0 h 8.5 v 9.0 h -8.5 Z"
        );
        assert_eq!(p[2], "");
        assert!(bars_svg(&[], &order, 10.0, 10.0)
            .iter()
            .all(String::is_empty));
    }

    #[test]
    fn colours_can_be_chosen_and_reset() {
        assert_eq!(default_colour("person"), PALETTE[0]);
        assert_eq!(default_colour("zebra"), default_colour("zebra"));
        assert!(PALETTE.contains(&default_colour("")));
        assert_eq!(valid_colour("#ABC"), Some("#aabbcc".into()));
        assert_eq!(valid_colour("#ff112233"), Some("#112233".into()));
        assert_eq!(valid_colour("red"), None);
        assert_eq!(valid_colour("#12345"), None);
        let s = with_colour("", "car", "#FF0000");
        assert_eq!(s, "car=#ff0000");
        let s = with_colour(&s, "person", "#00ff00");
        assert_eq!(s, "car=#ff0000,person=#00ff00");
        assert_eq!(colour(&s, "car"), "#ff0000");
        assert_eq!(colour(&s, "dog"), PALETTE[2]);
        assert_eq!(with_colour(&s, "car", ""), "person=#00ff00");
        assert_eq!(with_colour(&s, "a,b", "#000000"), s);
        assert_eq!(colour("car=nonsense,=#000000,junk", "car"), PALETTE[1]);
    }

    #[test]
    fn lifecycles_read_frigates_timeline() {
        let steps = lifecycle(
            &json!([
                {"timestamp": 112.0, "class_type": "gone", "data": {"box": [0.1, 0.1, 0.2, 0.5], "score": 0.8}},
                {"timestamp": 100.0, "class_type": "visible", "data": {"box": [0.5, 0.5, 0.1, 0.2], "score": 0.7}},
                {"timestamp": 104.0, "class_type": "entered_zone", "data": {"zones": ["porch", 3], "box": [1, "x"]}},
                "nonsense",
            ]),
            101.0,
        );
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[0].kind, "visible");
        assert_eq!(steps[0].offset, 0.0);
        assert!((steps[0].area - 0.02).abs() < 1e-9);
        assert_eq!(steps[1].zones, ["porch"]);
        assert_eq!(steps[1].bbox, None);
        assert!(steps[1].area < 0.0 && steps[1].score < 0.0);
        assert_eq!(steps[2].offset, 11.0);
        assert_eq!(lifecycle(&json!({}), 0.0), Vec::<Step>::new());
    }
}
