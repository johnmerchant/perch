use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    pub t: f64,
}

fn finite(v: &Value) -> Option<f64> {
    v.as_f64().filter(|f| f.is_finite())
}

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

pub const PARKED_WITHIN_FRAME_FRACTION: f64 = 0.04;

pub fn stationary(points: &[Point]) -> bool {
    let Some(first) = points.first() else {
        return false;
    };
    points
        .iter()
        .all(|p| (p.x - first.x).hypot(p.y - first.y) < PARKED_WITHIN_FRAME_FRACTION)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub id: String,
    pub label: String,
    pub sub_label: String,
    pub start: f64,
    pub end: Option<f64>,
    pub has_clip: bool,
    pub points: Vec<Point>,
    pub stationary: bool,
}

pub fn track(event: &Value) -> Track {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let points = parse_path(&event["data"]["path_data"]);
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

pub fn tracks(events: &Value) -> Vec<Track> {
    let mut list: Vec<Track> = events
        .as_array()
        .map(|a| a.iter().map(track).filter(|t| !t.id.is_empty()).collect())
        .unwrap_or_default();
    list.sort_by(|a, b| a.start.total_cmp(&b.start).then_with(|| a.id.cmp(&b.id)));
    list
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    pub day: f64,
    pub hidden: BTreeSet<String>,
    pub hours: Option<(i32, i32)>,
    pub hide_stationary: bool,
}

pub fn hour_of(start: f64, local_midnight: f64) -> Option<usize> {
    let hours_elapsed = ((start - local_midnight) / 3600.0).floor();
    if !hours_elapsed.is_finite() || !(0.0..24.0).contains(&hours_elapsed) {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(hours_elapsed as usize)
}

pub fn hour_range(hours: Option<(i32, i32)>) -> Option<(usize, usize)> {
    let (a, b) = hours?;
    let clamp = |h: i32| usize::try_from(h.clamp(0, 23)).unwrap_or(0);
    (a >= 0 && b >= 0).then(|| (clamp(a.min(b)), clamp(a.max(b))))
}

impl Filter {
    fn start_hour(&self, t: &Track) -> Option<usize> {
        if self.day > 0.0 {
            hour_of(t.start, self.day)
        } else {
            Some(0)
        }
    }
    fn in_hours(&self, t: &Track) -> bool {
        match (self.start_hour(t), hour_range(self.hours)) {
            (None, _) => false,
            (Some(_), None) => true,
            (Some(h), Some((a, b))) => (a..=b).contains(&h),
        }
    }
    fn keeps_still(&self, t: &Track) -> bool {
        !(self.hide_stationary && t.stationary)
    }
    pub fn shows(&self, t: &Track) -> bool {
        self.in_hours(t) && self.keeps_still(t) && !self.hidden.contains(&t.label)
    }
}

pub fn shown(tracks: &[Track], f: &Filter) -> Vec<usize> {
    (0..tracks.len()).filter(|&i| f.shows(&tracks[i])).collect()
}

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

pub fn hourly(tracks: &[Track], f: &Filter) -> Vec<BTreeMap<String, usize>> {
    let mut bins = vec![BTreeMap::new(); 24];
    for t in tracks
        .iter()
        .filter(|t| f.keeps_still(t) && !f.hidden.contains(&t.label))
    {
        if let Some(h) = f.start_hour(t) {
            *bins[h].entry(t.label.clone()).or_default() += 1;
        }
    }
    bins
}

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

fn push_one_decimal(out: &mut String, v: f64) {
    let v = if v.is_finite() { v } else { 0.0 };
    let _ = write!(out, "{:.1} ", (v * 10.0).round() / 10.0 + 0.0);
}

pub fn scaled(points: &[Point], w: f64, h: f64) -> Vec<(f64, f64)> {
    let (w, h) = (drawable_size(w), drawable_size(h));
    let mut out: Vec<(f64, f64)> = Vec::with_capacity(points.len());
    for p in points {
        let q = (p.x * w, p.y * h);
        if out.last() != Some(&q) {
            out.push(q);
        }
    }
    out
}

fn drawable_size(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 100_000.0)
    } else {
        0.0
    }
}

pub fn catmull_rom_svg(pts: &[(f64, f64)]) -> String {
    let mut out = String::new();
    if pts.len() < 2 {
        return out;
    }
    out.push_str("M ");
    push_one_decimal(&mut out, pts[0].0);
    push_one_decimal(&mut out, pts[0].1);
    for i in 0..pts.len() - 1 {
        let p0 = pts[i.saturating_sub(1)];
        let (p1, p2) = (pts[i], pts[i + 1]);
        let p3 = pts[(i + 2).min(pts.len() - 1)];
        out.push_str("C ");
        push_one_decimal(&mut out, p1.0 + (p2.0 - p0.0) / 6.0);
        push_one_decimal(&mut out, p1.1 + (p2.1 - p0.1) / 6.0);
        push_one_decimal(&mut out, p2.0 - (p3.0 - p1.0) / 6.0);
        push_one_decimal(&mut out, p2.1 - (p3.1 - p1.1) / 6.0);
        push_one_decimal(&mut out, p2.0);
        push_one_decimal(&mut out, p2.1);
    }
    out.truncate(out.trim_end().len());
    out
}

pub fn arrow_svg(pts: &[(f64, f64)], size: f64) -> String {
    let mut out = String::new();
    let [.., a, b] = pts else { return out };
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy);
    if len <= f64::EPSILON || !len.is_finite() {
        return out;
    }
    let (ux, uy) = (dx / len, dy / len);
    let size = drawable_size(size);
    let back = (b.0 - ux * size, b.1 - uy * size);
    let across = (-uy * size * 0.6, ux * size * 0.6);
    out.push_str("M ");
    for p in [
        *b,
        (back.0 + across.0, back.1 + across.1),
        (back.0 - across.0, back.1 - across.1),
    ] {
        push_one_decimal(&mut out, p.0);
        push_one_decimal(&mut out, p.1);
        out.push_str("L ");
    }
    out.truncate(out.len() - 2);
    out.push('Z');
    out
}

fn distance_to_segment(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.0 - (a.0 + t * dx)).hypot(p.1 - (a.1 + t * dy))
}

pub fn nearest(paths: &[Vec<(f64, f64)>], p: (f64, f64), within: f64) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, pts) in paths.iter().enumerate() {
        let d = match pts.as_slice() {
            [] => continue,
            [only] => (p.0 - only.0).hypot(p.1 - only.1),
            _ => pts
                .windows(2)
                .map(|w| distance_to_segment(p, w[0], w[1]))
                .fold(f64::INFINITY, f64::min),
        };
        if d <= within && best.is_none_or(|(_, b)| d < b) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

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

pub fn bars_svg(
    bins: &[BTreeMap<String, usize>],
    bottom_first: &[String],
    w: f64,
    h: f64,
) -> Vec<String> {
    let (w, h) = (drawable_size(w), drawable_size(h));
    let max = bins
        .iter()
        .map(|b| b.values().sum::<usize>())
        .max()
        .unwrap_or(0);
    let mut paths = vec![String::new(); bottom_first.len()];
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
        for (i, label) in bottom_first.iter().enumerate() {
            let Some(&n) = bin.get(label) else { continue };
            #[allow(clippy::cast_precision_loss)]
            let height = n as f64 * unit;
            let top = bottom - height;
            let height_less_gap = (height - 1.0).max(0.5);
            let out = &mut paths[i];
            out.push_str("M ");
            push_one_decimal(out, x);
            push_one_decimal(out, top);
            out.push_str("h ");
            push_one_decimal(out, slot - gap);
            out.push_str("v ");
            push_one_decimal(out, height_less_gap);
            out.push_str("h ");
            push_one_decimal(out, gap - slot);
            out.push_str("Z ");
            bottom = top;
        }
    }
    for p in &mut paths {
        p.truncate(p.trim_end().len());
    }
    paths
}

const BLUE: &str = "#257de0";
const ORANGE: &str = "#f47230";
const AQUA: &str = "#00b894";
const YELLOW: &str = "#f2a600";
const MAGENTA: &str = "#ee7fac";
const GREEN: &str = "#008a17";
const VIOLET: &str = "#6a4ce2";
const RED: &str = "#ec4647";

pub const COLOUR_BLIND_SAFE_PALETTE: [&str; 8] =
    [BLUE, ORANGE, AQUA, YELLOW, MAGENTA, GREEN, VIOLET, RED];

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
    COLOUR_BLIND_SAFE_PALETTE[slot % COLOUR_BLIND_SAFE_PALETTE.len()]
}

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

pub fn colour(setting: &str, label: &str) -> String {
    chosen_colours(setting)
        .remove(label)
        .unwrap_or_else(|| default_colour(label).to_owned())
}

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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub kind: String,
    pub time: f64,
    pub seconds_into_clip: f64,
    pub score: f64,
    pub frame_share: f64,
    pub bbox: Option<[f64; 4]>,
    pub zones: Vec<String>,
    pub attribute: String,
}

pub fn lifecycle(timeline: &Value, clip_start: f64) -> Vec<Step> {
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
                seconds_into_clip: if clip_start.is_finite() {
                    (time - clip_start).max(0.0)
                } else {
                    0.0
                },
                score: finite(&data["score"]).unwrap_or(-1.0),
                frame_share: bbox.map_or(-1.0, |b| (b[2] * b[3]).clamp(0.0, 1.0)),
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
    }

    #[test]
    fn odd_path_entries_are_kept_in_frame_or_left_out() {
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
        assert!(stationary(&[pt(0.5, 0.5, 0.0)]));
        assert!(stationary(&[pt(0.5, 0.5, 0.0), pt(0.51, 0.5, 1.0)]));
        assert!(!stationary(&[pt(0.1, 0.5, 0.0), pt(0.5, 0.5, 9.0)]));
    }

    #[test]
    fn an_object_without_a_path_is_not_taken_for_parked() {
        assert!(!stationary(&[]));
    }

    fn ev(id: &str, label: &str, start: f64, path: &Value) -> Value {
        json!({"id": id, "label": label, "start_time": start, "end_time": start + 10.0,
               "has_clip": true, "data": {"path_data": path}})
    }

    const MIDNIGHT: f64 = 864_000.0;

    fn day_of_tracks() -> Vec<Track> {
        let moving = json!([[[0.1, 0.9], 0], [[0.5, 0.5], 1], [[0.9, 0.2], 2]]);
        let parked = json!([[[0.5, 0.5], 0], [[0.5, 0.51], 1]]);
        tracks(&json!([
            ev("c", "car", MIDNIGHT + 3600.0 * 8.5, &parked),
            ev("a", "person", MIDNIGHT + 3600.0 * 8.2, &moving),
            ev("b", "person", MIDNIGHT + 3600.0 * 9.1, &moving),
            ev("d", "dog", MIDNIGHT + 3600.0 * 14.0, &json!(null)),
            ev("day before", "person", MIDNIGHT - 5.0, &moving),
            ev("day after", "person", MIDNIGHT + 86_400.0, &moving),
            {"label": "no id"},
        ]))
    }

    #[test]
    fn tracks_come_in_time_order() {
        let t = day_of_tracks();
        let ids: Vec<&str> = t.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["day before", "a", "c", "b", "d", "day after"]);
        assert!(t[2].stationary && !t[1].stationary && !t[4].stationary);
        assert_eq!(t[1].end, Some(MIDNIGHT + 3600.0 * 8.2 + 10.0));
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
            day: MIDNIGHT,
            ..Filter::default()
        };
        assert_eq!(ids(&f), ["a", "c", "b", "d"]);
        f.hours = Some((9, 8));
        assert_eq!(ids(&f), ["a", "c", "b"]);
        f.hide_stationary = true;
        assert_eq!(ids(&f), ["a", "b"]);
        f.hidden.insert("person".into());
        assert_eq!(ids(&f), Vec::<&str>::new());
    }

    #[test]
    fn without_a_day_every_object_is_shown() {
        let t = day_of_tracks();
        assert_eq!(shown(&t, &Filter::default()).len(), t.len());
    }

    #[test]
    fn hidden_labels_are_still_counted_so_they_can_come_back() {
        let t = day_of_tracks();
        let mut f = Filter {
            day: MIDNIGHT,
            hidden: ["person".to_owned()].into(),
            hours: Some((9, 8)),
            hide_stationary: true,
        };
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
    }

    #[test]
    fn chosen_hours_come_in_either_order() {
        assert_eq!(hour_range(Some((5, 2))), Some((2, 5)));
        assert_eq!(hour_range(Some((-1, 2))), None);
        assert_eq!(hour_range(Some((30, 30))), Some((23, 23)));
    }

    #[test]
    fn the_chart_shows_every_hour_whichever_are_chosen() {
        let t = day_of_tracks();
        let mut f = Filter {
            day: MIDNIGHT,
            hours: Some((14, 14)),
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
    fn the_busiest_hour_is_the_earliest_of_a_tie() {
        let mut bins = vec![BTreeMap::new(); 24];
        bins[9].insert("car".to_owned(), 2);
        bins[7].insert("person".to_owned(), 2);
        assert_eq!(busiest(&bins), Some((7, 2)));
    }

    #[test]
    fn smooth_lines_pass_through_their_points() {
        assert_eq!(catmull_rom_svg(&[]), "");
        assert_eq!(catmull_rom_svg(&[(1.0, 2.0)]), "");
        assert_eq!(
            catmull_rom_svg(&[(0.0, 0.0), (60.0, 0.0)]),
            "M 0.0 0.0 C 10.0 0.0 50.0 0.0 60.0 0.0"
        );
        let s = catmull_rom_svg(&[(0.0, 0.0), (60.0, 0.0), (60.0, 60.0)]);
        assert!(s.starts_with("M 0.0 0.0 C "));
        assert!(s.ends_with(" 60.0 60.0"));
        assert_eq!(s.matches('C').count(), 2);
    }

    #[test]
    fn repeated_points_are_dropped_when_scaled() {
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
    fn positions_follow_the_path_and_stop_at_its_ends() {
        let p = [pt(0.0, 0.0, 10.0), pt(1.0, 0.0, 20.0), pt(1.0, 1.0, 30.0)];
        assert_eq!(position_at(&p, 0.0), Some((0.0, 0.0)));
        assert_eq!(position_at(&p, 15.0), Some((0.5, 0.0)));
        assert_eq!(position_at(&p, 25.0), Some((1.0, 0.5)));
        assert_eq!(position_at(&p, 99.0), Some((1.0, 1.0)));
        assert_eq!(position_at(&[], 1.0), None);
    }

    #[test]
    fn bars_stack_labels_from_the_bottom_up() {
        let mut bins = vec![BTreeMap::new(); 24];
        bins[0].insert("person".to_owned(), 2);
        bins[0].insert("car".to_owned(), 2);
        bins[1].insert("car".to_owned(), 1);
        let order = ["person".to_owned(), "car".to_owned(), "dog".to_owned()];
        let p = bars_svg(&bins, &order, 240.0, 40.0);
        assert_eq!(p.len(), 3);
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
    fn a_label_without_a_chosen_colour_keeps_its_own() {
        assert_eq!(default_colour("person"), COLOUR_BLIND_SAFE_PALETTE[0]);
        assert_eq!(default_colour("zebra"), default_colour("zebra"));
        assert!(COLOUR_BLIND_SAFE_PALETTE.contains(&default_colour("")));
    }

    #[test]
    fn colours_are_read_as_qt_writes_them_with_alpha_first() {
        assert_eq!(valid_colour("#ABC"), Some("#aabbcc".into()));
        assert_eq!(valid_colour("#ff112233"), Some("#112233".into()));
        assert_eq!(valid_colour("red"), None);
        assert_eq!(valid_colour("#12345"), None);
    }

    #[test]
    fn colours_can_be_chosen_and_reset() {
        let s = with_colour("", "car", "#FF0000");
        assert_eq!(s, "car=#ff0000");
        let s = with_colour(&s, "person", "#00ff00");
        assert_eq!(s, "car=#ff0000,person=#00ff00");
        assert_eq!(colour(&s, "car"), "#ff0000");
        assert_eq!(colour(&s, "dog"), COLOUR_BLIND_SAFE_PALETTE[2]);
        assert_eq!(with_colour(&s, "car", ""), "person=#00ff00");
        assert_eq!(with_colour(&s, "a,b", "#000000"), s);
        assert_eq!(
            colour("car=nonsense,=#000000,junk", "car"),
            COLOUR_BLIND_SAFE_PALETTE[1]
        );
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
        assert_eq!(steps[0].seconds_into_clip, 0.0);
        assert!((steps[0].frame_share - 0.02).abs() < 1e-9);
        assert_eq!(steps[1].zones, ["porch"]);
        assert_eq!(steps[1].bbox, None);
        assert_eq!(steps[2].seconds_into_clip, 11.0);
        assert_eq!(lifecycle(&json!({}), 0.0), Vec::<Step>::new());
    }

    #[test]
    fn a_step_without_a_box_or_score_has_them_negative() {
        let steps = lifecycle(
            &json!([{"timestamp": 104.0, "data": {"box": [1, "x"]}}]),
            101.0,
        );
        assert!(steps[0].frame_share < 0.0 && steps[0].score < 0.0);
    }
}
