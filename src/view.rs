use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub const W: usize = 48;
pub const H: usize = 27;

const ROWS_OF_CAMERA_TEXT: usize = 3;
const INFRARED_BELOW_COLOURFULNESS: f32 = 4.0;
const DARK_BELOW_MEAN: f32 = 20.0;
const LAMP_ABOVE: u8 = 40;
const GREYS_OF_A_LAMP: usize = 6;
const COVERED_SHARE_OF_USUAL_DETAIL: f32 = 0.15;
const COVERED_SHARE_OF_USUAL_BEST_PART: f32 = 0.25;
const LEAST_COMPARABLE_DETAIL: f32 = 1.5;
const SAME_VIEW_LIKENESS: f32 = 0.4;
const OTHER_VIEW_LIKENESS: f32 = 0.25;
const SAME_VIEW_MATCHING_PARTS: f32 = 0.35;
const OTHER_VIEW_MATCHING_PARTS: f32 = 0.2;
const BACK_IN_PLACE_MATCHING_PARTS: f32 = 0.5;
const TURNED_VIEW_LIKENESS: f32 = 0.55;
const TURNED_VIEW_BEATS_IN_PLACE_BY: f32 = 0.25;
const STEADY_VIEW_LIKENESS: f32 = 0.5;
const ACCEPT_NEW_VIEW_AFTER_SECONDS: f64 = 86_400.0;
const VIEWS_KEPT_PER_LIGHT: usize = 6;
const SAME_FILE_COUNTS_WITHIN_SECONDS: f64 = 3600.0;
const MIDDAY_HOURS: std::ops::Range<usize> = 10..16;
const SUDDEN_WITHIN_SECONDS: f64 = 600.0;
const WELL_LIT_ABOVE_MEAN: f32 = 40.0;
const FOLLOW_BY_ONE_IN: u8 = 8;
const POLE_SHAKE: isize = 1;
const FURTHEST_ACROSS_SHARING_HALF: isize = 20;
const FURTHEST_DOWN_SHARING_HALF: isize = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub grey: Vec<u8>,
    pub colour: f32,
    pub source: String,
    pub hash: u64,
}

impl Picture {
    pub fn read(bytes: &[u8], source: &str) -> Option<Picture> {
        use cxx_qt_lib::{AspectRatioMode, QImage, TransformationMode};
        use std::hash::{Hash, Hasher};
        let image = QImage::from_data(bytes, None)?;
        let (width, height) = (i32::try_from(W).ok()?, i32::try_from(H).ok()?);
        if image.width() < width || image.height() < height {
            return None;
        }
        let tiny = image.scaled(
            width,
            height,
            AspectRatioMode::IgnoreAspectRatio,
            TransformationMode::SmoothTransformation,
        );
        let mut grey = Vec::with_capacity(W * H);
        let mut colour = 0.0;
        for y in 0..height {
            for x in 0..width {
                let c = tiny.pixel_color(x, y);
                let (r, g, b) = (c.red(), c.green(), c.blue());
                grey.push(u8::try_from((r * 299 + g * 587 + b * 114) / 1000).unwrap_or(u8::MAX));
                let colourfulness = r.max(g).max(b) - r.min(g).min(b);
                colour += small_as_f32(colourfulness);
            }
        }
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut hasher);
        Some(Picture {
            grey,
            colour: colour / small_as_f32(width * height),
            source: format!("{source} {}", image.height()),
            hash: hasher.finish(),
        })
    }

    fn infrared(&self) -> bool {
        self.colour < INFRARED_BELOW_COLOURFULNESS
    }

    fn light(&self) -> usize {
        if self.infrared() {
            IN_INFRARED
        } else {
            IN_COLOUR
        }
    }

    fn without_camera_text(&self) -> &[u8] {
        self.grey
            .get(ROWS_OF_CAMERA_TEXT * W..(H - ROWS_OF_CAMERA_TEXT) * W)
            .unwrap_or(&[])
    }

    fn mean(&self) -> f32 {
        let m = self.without_camera_text();
        m.iter().map(|v| f32::from(*v)).sum::<f32>() / count_or_one(m.len())
    }

    fn dark(&self) -> bool {
        let lights = self
            .without_camera_text()
            .iter()
            .filter(|v| **v > LAMP_ABOVE)
            .count();
        self.mean() < DARK_BELOW_MEAN && lights < GREYS_OF_A_LAMP
    }
}

fn small_as_f32(n: i32) -> f32 {
    f32::from(i16::try_from(n).unwrap_or(i16::MAX))
}
fn count_or_one(n: usize) -> f32 {
    f32::from(u16::try_from(n).unwrap_or(u16::MAX)).max(1.0)
}

const PART_WIDTH: usize = 8;
const PART_HEIGHT: usize = 7;
const PARTS_ACROSS: usize = 6;
const PARTS_DOWN: usize = 3;
const PARTS: usize = PARTS_ACROSS * PARTS_DOWN;
fn part(x: usize, y: usize) -> usize {
    ((y - ROWS_OF_CAMERA_TEXT) / PART_HEIGHT).min(PARTS_DOWN - 1) * PARTS_ACROSS + x / PART_WIDTH
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Detail {
    all: f32,
    best_part: f32,
}

impl Detail {
    fn follow(&mut self, now: Detail) {
        self.all += (now.all - self.all) / f32::from(FOLLOW_BY_ONE_IN);
        self.best_part += (now.best_part - self.best_part) / f32::from(FOLLOW_BY_ONE_IN);
    }
}

fn detail(grey: &[u8]) -> Detail {
    let at = |x: usize, y: usize| grey.get(y * W + x).map_or(0.0, |v| f32::from(*v));
    let mut sums = [0.0_f32; PARTS];
    let mut counts = [0.0_f32; PARTS];
    for y in ROWS_OF_CAMERA_TEXT..H - ROWS_OF_CAMERA_TEXT {
        for x in 1..W - 1 {
            let from_neighbours =
                (at(x, y) * 4.0 - at(x - 1, y) - at(x + 1, y) - at(x, y - 1) - at(x, y + 1)).abs()
                    / 4.0;
            sums[part(x, y)] += from_neighbours;
            counts[part(x, y)] += 1.0;
        }
    }
    let best_part = sums
        .iter()
        .zip(counts)
        .map(|(s, n)| s / n.max(1.0))
        .fold(0.0, f32::max);
    Detail {
        all: sums.iter().sum::<f32>() / counts.iter().sum::<f32>().max(1.0),
        best_part,
    }
}

fn structure(grey: &[u8]) -> Vec<f32> {
    const AROUND: usize = 2;
    const NOISE_ON_A_FLAT_WALL: f32 = 4.0;
    let mut out = Vec::with_capacity(W * H);
    for y in 0..H {
        for x in 0..W {
            let (mut sum, mut squares, mut n) = (0.0, 0.0, 0.0);
            for v in y.saturating_sub(AROUND)..(y + AROUND + 1).min(H) {
                for u in x.saturating_sub(AROUND)..(x + AROUND + 1).min(W) {
                    let g = grey.get(v * W + u).map_or(0.0, |g| f32::from(*g));
                    sum += g;
                    squares += g * g;
                    n += 1.0;
                }
            }
            let mean: f32 = sum / n;
            let spread = (squares / n - mean * mean).max(0.0).sqrt();
            let own = grey.get(y * W + x).map_or(0.0, |g| f32::from(*g));
            out.push((own - mean) / (spread + NOISE_ON_A_FLAT_WALL));
        }
    }
    out
}

#[derive(Clone, Copy, Debug)]
struct Likeness {
    overall: f32,
    matching_parts: f32,
}

fn likeness_moved_by(now: &[f32], usual: &[f32], dx: isize, dy: isize) -> Likeness {
    const EMPTY_BELOW_SHARE_OF_FULLEST: f32 = 0.2;
    let mut both = [0.0_f32; PARTS];
    let mut new = [0.0_f32; PARTS];
    let mut old = [0.0_f32; PARTS];
    for y in ROWS_OF_CAMERA_TEXT..H - ROWS_OF_CAMERA_TEXT {
        let Some(v) = y
            .checked_add_signed(dy)
            .filter(|v| (ROWS_OF_CAMERA_TEXT..H - ROWS_OF_CAMERA_TEXT).contains(v))
        else {
            continue;
        };
        for x in 0..W {
            let Some(u) = x.checked_add_signed(dx).filter(|u| *u < W) else {
                continue;
            };
            let (n, o) = (now[y * W + x], usual[v * W + u]);
            let at = part(x, y);
            both[at] += n * o;
            new[at] += n * n;
            old[at] += o * o;
        }
    }
    let score = |both: f32, new: f32, old: f32| both / (new * old).sqrt().max(1e-3);
    let overall = score(both.iter().sum(), new.iter().sum(), old.iter().sum());
    let fullest = old.iter().copied().fold(0.0, f32::max);
    let (mut same, mut parts) = (0.0, 0.0);
    for i in 0..PARTS {
        let has_something_usually = old[i] > fullest * EMPTY_BELOW_SHARE_OF_FULLEST;
        if has_something_usually {
            parts += 1.0;
            if score(both[i], new[i], old[i]) > SAME_VIEW_LIKENESS {
                same += 1.0;
            }
        }
    }
    Likeness {
        overall,
        matching_parts: same / f32::max(parts, 1.0),
    }
}

fn likeness_in_place(now: &[f32], usual: &[f32]) -> Likeness {
    let mut best = Likeness {
        overall: -1.0,
        matching_parts: 0.0,
    };
    for dy in -POLE_SHAKE..=POLE_SHAKE {
        for dx in -POLE_SHAKE..=POLE_SHAKE {
            let here = likeness_moved_by(now, usual, dx, dy);
            best.overall = best.overall.max(here.overall);
            best.matching_parts = best.matching_parts.max(here.matching_parts);
        }
    }
    best
}

fn likeness_to_one_side(now: &[f32], usual: &[f32]) -> f32 {
    let mut best = -1.0_f32;
    for dy in -FURTHEST_DOWN_SHARING_HALF..=FURTHEST_DOWN_SHARING_HALF {
        for dx in -FURTHEST_ACROSS_SHARING_HALF..=FURTHEST_ACROSS_SHARING_HALF {
            if dx.abs() > 2 || dy.abs() > 2 {
                best = best.max(likeness_moved_by(now, usual, dx, dy).overall);
            }
        }
    }
    best
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    pub frozen: Option<bool>,
    pub dark: Option<bool>,
    pub covered: Option<bool>,
    pub moved: Option<bool>,
    pub accepted: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct When {
    pub time: f64,
    pub day: i64,
    pub hour: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub covered: bool,
    pub moved: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Usual {
    grey: Vec<u8>,
    structure: Vec<f32>,
    matched_at: f64,
}

type ByLight<T> = [T; 2];
const IN_COLOUR: usize = 0;
const IN_INFRARED: usize = 1;

type LastEightDays = u8;
const TODAY: LastEightDays = 1;

#[derive(Clone, Debug, Default)]
pub struct Camera {
    views: ByLight<Vec<Usual>>,
    detail: ByLight<Option<Detail>>,
    light_at_hour: [LastEightDays; 24],
    dark_at_hour: [LastEightDays; 24],
    day: i64,
    moved_since: Option<f64>,
    not_saved: NotSaved,
}

#[derive(Clone, Debug, Default)]
struct NotSaved {
    last: Option<(Picture, f64)>,
    files: BTreeMap<String, (u64, f64)>,
    wrongly_dark: bool,
}

impl Camera {
    fn new_day(&mut self, day: i64) {
        let passed = u32::try_from((day - self.day).clamp(0, 8)).unwrap_or(8);
        if passed > 0 {
            for d in self.light_at_hour.iter_mut().chain(&mut self.dark_at_hour) {
                *d = d.checked_shl(passed).unwrap_or(0);
            }
            self.day = day;
        }
    }

    fn always_light_around(&self, hour: usize) -> bool {
        let hours_dusk_may_move_by = [23, 0, 1];
        hours_dusk_may_move_by.iter().all(|k| {
            let h = (hour + k) % 24;
            self.light_at_hour[h] & !TODAY != 0 && self.dark_at_hour[h] & !TODAY == 0
        })
    }

    fn watched_before_today_at(&self, hour: usize) -> bool {
        (self.light_at_hour[hour % 24] | self.dark_at_hour[hour % 24]) & !TODAY != 0
    }

    pub fn look(&mut self, p: Picture, when: When, what: Look) -> Seen {
        if p.grey.len() != W * H {
            return Seen::default();
        }
        self.new_day(when.day);
        let hour = when.hour % 24;
        let mut seen = Seen::default();
        let dark = p.dark();
        let has_sensor_noise = !dark && detail(&p.grey).all >= LEAST_COMPARABLE_DETAIL;
        if has_sensor_noise {
            if let Some((hash, _)) = self.not_saved.files.get(&p.source) {
                seen.frozen = Some(*hash == p.hash);
            }
            self.not_saved
                .files
                .retain(|_, (_, at)| when.time - *at < SAME_FILE_COUNTS_WITHIN_SECONDS);
            self.not_saved
                .files
                .insert(p.source.clone(), (p.hash, when.time));
        }
        if what == Look::default() {
            return seen;
        }
        if dark {
            let suddenly_at_midday = MIDDAY_HOURS.contains(&hour)
                && self.not_saved.last.as_ref().is_some_and(|(l, at)| {
                    when.time - at < SUDDEN_WITHIN_SECONDS && l.mean() > WELL_LIT_ABOVE_MEAN
                });
            if self.not_saved.wrongly_dark || suddenly_at_midday || self.always_light_around(hour) {
                self.not_saved.wrongly_dark = true;
                seen.dark = Some(true);
            } else {
                self.dark_at_hour[hour] |= TODAY;
            }
        } else {
            self.not_saved.wrongly_dark = false;
            self.light_at_hour[hour] |= TODAY;
            seen.dark = Some(false);
            self.look_for_covered_or_moved(&p, when, what, &mut seen);
        }
        self.not_saved.last = Some((p, when.time));
        seen
    }

    fn look_for_covered_or_moved(&mut self, p: &Picture, when: When, what: Look, seen: &mut Seen) {
        let mode = p.light();
        let now = detail(&p.grey);
        let usual_in_other_light = self.detail[1 - mode];
        if let Some(usual) = self.detail[mode].or(usual_in_other_light) {
            let blank = now.all < usual.all * COVERED_SHARE_OF_USUAL_DETAIL
                && now.best_part < usual.best_part * COVERED_SHARE_OF_USUAL_BEST_PART;
            seen.covered = Some(blank && usual.all >= LEAST_COMPARABLE_DETAIL);
        }
        if seen.covered == Some(true) || now.all < LEAST_COMPARABLE_DETAIL {
            return;
        }
        if !what.moved {
            self.detail[mode].get_or_insert(now).follow(now);
            return;
        }
        let shown = structure(&p.grey);
        let known = &self.views[mode];
        let best = known
            .iter()
            .enumerate()
            .map(|(i, u)| (i, likeness_in_place(&shown, &u.structure)))
            .max_by(|a, b| a.1.overall.total_cmp(&b.1.overall));
        let Some((nearest, likeness)) = best else {
            if self.moved_since.is_none() {
                self.remember(mode, p, shown, now, when.time);
            }
            return;
        };
        let same = likeness.overall;
        let parts = known
            .iter()
            .map(|u| likeness_in_place(&shown, &u.structure).matching_parts)
            .fold(likeness.matching_parts, f32::max);
        let enough_parts_match = match self.moved_since {
            None => parts >= SAME_VIEW_MATCHING_PARTS,
            Some(_) => parts >= BACK_IN_PLACE_MATCHING_PARTS && same >= OTHER_VIEW_LIKENESS,
        };
        if same >= SAME_VIEW_LIKENESS || enough_parts_match {
            seen.moved = Some(false);
            self.moved_since = None;
            if same >= SAME_VIEW_LIKENESS {
                self.follow(mode, nearest, p, now, when.time);
            }
            return;
        }
        let steady = self.not_saved.last.as_ref().is_some_and(|(l, _)| {
            l.infrared() == p.infrared()
                && likeness_in_place(&shown, &structure(&l.grey)).overall >= STEADY_VIEW_LIKENESS
        });
        if !steady {
            return;
        }
        let found_by_slow_search = || {
            known.iter().any(|u| {
                let found = likeness_to_one_side(&shown, &u.structure);
                found >= TURNED_VIEW_LIKENESS && found - same >= TURNED_VIEW_BEATS_IN_PLACE_BY
            })
        };
        let turned = self.moved_since.is_some() || found_by_slow_search();
        let changed = same < OTHER_VIEW_LIKENESS && parts <= OTHER_VIEW_MATCHING_PARTS;
        if turned || (changed && self.watched_before_today_at(when.hour)) {
            let since = *self.moved_since.get_or_insert(when.time);
            if when.time - since >= ACCEPT_NEW_VIEW_AFTER_SECONDS {
                self.accept(p, when.time);
                seen.accepted = true;
            } else {
                seen.moved = Some(true);
            }
        } else if changed {
            self.remember(mode, p, shown, now, when.time);
        }
    }

    fn remember(&mut self, mode: usize, p: &Picture, shown: Vec<f32>, now: Detail, time: f64) {
        let views = &mut self.views[mode];
        if views.len() >= VIEWS_KEPT_PER_LIGHT {
            let oldest = (0..views.len())
                .min_by(|a, b| views[*a].matched_at.total_cmp(&views[*b].matched_at));
            if let Some(i) = oldest {
                views.remove(i);
            }
        }
        views.push(Usual {
            grey: p.grey.clone(),
            structure: shown,
            matched_at: time,
        });
        self.detail[mode].get_or_insert(now);
    }

    fn follow(&mut self, mode: usize, i: usize, p: &Picture, now: Detail, time: f64) {
        let Some(view) = self.views[mode].get_mut(i) else {
            return;
        };
        for (u, g) in view.grey.iter_mut().zip(&p.grey) {
            let n = u16::from(FOLLOW_BY_ONE_IN);
            let v = (u16::from(*u) * (n - 1) + u16::from(*g) + n / 2) / n;
            *u = u8::try_from(v).unwrap_or(u8::MAX);
        }
        view.structure = structure(&view.grey);
        view.matched_at = time;
        self.detail[mode].get_or_insert(now).follow(now);
    }

    fn accept(&mut self, p: &Picture, time: f64) {
        self.views = Default::default();
        self.detail = Default::default();
        self.moved_since = None;
        let shown = structure(&p.grey);
        self.remember(p.light(), p, shown, detail(&p.grey), time);
    }

    fn learn_from_the_next_picture(&mut self) {
        self.views = Default::default();
        self.moved_since = None;
    }

    fn to_json(&self) -> Value {
        let views = |i: usize| -> Vec<Value> {
            self.views[i]
                .iter()
                .map(|u| json!({"grey": hex(&u.grey), "matched": u.matched_at}))
                .collect()
        };
        let detail = |i: usize| self.detail[i].map(|d| json!([d.all, d.best_part]));
        json!({
            "colour": views(IN_COLOUR), "infrared": views(IN_INFRARED),
            "detail": [detail(IN_COLOUR), detail(IN_INFRARED)],
            "light": self.light_at_hour, "dark": self.dark_at_hour, "day": self.day,
            "movedSince": self.moved_since,
        })
    }

    fn parse(v: &Value) -> Camera {
        let views = |key: &str| -> Vec<Usual> {
            v[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|u| {
                    let grey = unhex(u["grey"].as_str()?).filter(|g| g.len() == W * H)?;
                    Some(Usual {
                        structure: structure(&grey),
                        grey,
                        matched_at: u["matched"].as_f64()?,
                    })
                })
                .take(VIEWS_KEPT_PER_LIGHT)
                .collect()
        };
        #[allow(clippy::cast_possible_truncation, reason = "figures of about 1 to 50")]
        let detail = |i: usize| {
            Some(Detail {
                all: v["detail"][i][0].as_f64()? as f32,
                best_part: v["detail"][i][1].as_f64()? as f32,
            })
        };
        let hours = |key: &str| {
            let mut out = [0; 24];
            for (o, d) in out.iter_mut().zip(v[key].as_array().into_iter().flatten()) {
                *o = d.as_u64().and_then(|d| u8::try_from(d).ok()).unwrap_or(0);
            }
            out
        };
        Camera {
            views: [views("colour"), views("infrared")],
            detail: [detail(IN_COLOUR), detail(IN_INFRARED)],
            light_at_hour: hours("light"),
            dark_at_hour: hours("dark"),
            day: v["day"].as_i64().unwrap_or(0),
            moved_since: v["movedSince"].as_f64(),
            ..Camera::default()
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    s.as_bytes()
        .chunks(2)
        .map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok())
        .collect()
}

#[derive(Default)]
pub struct Views(BTreeMap<String, Camera>);

impl Views {
    pub fn parse(text: &str) -> Views {
        let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        Views(
            v.as_object()
                .into_iter()
                .flatten()
                .map(|(k, c)| (k.clone(), Camera::parse(c)))
                .collect(),
        )
    }

    pub fn to_json(&self) -> String {
        let all: Map<String, Value> = self
            .0
            .iter()
            .map(|(k, c)| (k.clone(), c.to_json()))
            .collect();
        Value::Object(all).to_string()
    }

    pub fn look(&mut self, camera: &str, p: Picture, when: When, what: Look) -> Seen {
        self.0
            .entry(camera.to_owned())
            .or_default()
            .look(p, when, what)
    }

    pub fn accept(&mut self, camera: &str) {
        if let Some(c) = self.0.get_mut(camera) {
            if let Some((p, at)) = c.not_saved.last.clone() {
                c.accept(&p, at);
            } else {
                c.learn_from_the_next_picture();
            }
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub struct Scene {
        seed: u64,
    }

    #[derive(Clone, Copy)]
    pub struct Light {
        pub turn: (i32, i32),
        pub level: f32,
        pub infrared: bool,
        pub shadow: i32,
        pub fog: f32,
        pub rain: bool,
        pub headlights: bool,
        pub share_hidden_by_a_lorry: f32,
        pub only_lamps: bool,
    }

    pub const DAY: Light = Light {
        turn: (0, 0),
        level: 1.0,
        infrared: false,
        shadow: 0,
        fog: 0.0,
        rain: false,
        headlights: false,
        share_hidden_by_a_lorry: 0.0,
        only_lamps: false,
    };
    pub const NIGHT: Light = Light {
        infrared: true,
        level: 0.8,
        ..DAY
    };

    const INFRARED_COLOUR_AFTER_JPEG: f32 = 1.0;

    fn mix(mut n: u64) -> u64 {
        n = (n ^ (n >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        n = (n ^ (n >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        n ^ (n >> 31)
    }
    fn noise_from_0_to_1(seed: u64, x: i32, y: i32) -> f32 {
        let n = mix(seed
            ^ mix(u64::from(x.unsigned_abs()) * 2 + u64::from(x < 0))
            ^ mix(u64::from(y.unsigned_abs()) * 131 + 7 + u64::from(y < 0)));
        f32::from(u16::try_from(n & 0xFFFF).unwrap()) / 65535.0
    }

    impl Scene {
        pub fn new(seed: u64) -> Scene {
            Scene { seed }
        }

        fn brightness_at(&self, x: i32, y: i32, light: Light) -> f32 {
            const BOX: i32 = 5;
            let s = self.seed;
            let (bx, by) = (x.div_euclid(BOX), y.div_euclid(BOX));
            let is_leaves = noise_from_0_to_1(s, bx, by) < 0.4;
            let is_edge_of_box = x.rem_euclid(BOX) == 0;
            let mut v = 50.0 + 150.0 * noise_from_0_to_1(s ^ 1, bx, by);
            if is_leaves {
                let leaf = noise_from_0_to_1(s ^ 2, x, y);
                v = if light.infrared {
                    150.0 + 90.0 * leaf
                } else {
                    40.0 + 70.0 * leaf
                };
            } else if is_edge_of_box {
                v *= 0.6;
            }
            let in_shadow = (x + y / 2 + light.shadow).rem_euclid(40) < 9;
            if !light.infrared && in_shadow {
                v *= 0.55;
            }
            v
        }

        pub fn picture(&self, light: Light, frame: u64) -> Picture {
            let mut grey = Vec::new();
            for y in 0..27 {
                for x in 0..48 {
                    let (u, v) = (x + light.turn.0, y + light.turn.1);
                    let mut g = self.brightness_at(u, v, light);
                    if light.only_lamps {
                        let lamp =
                            noise_from_0_to_1(self.seed ^ 9, u.div_euclid(6), v.div_euclid(6))
                                > 0.8;
                        g *= if lamp { 0.9 } else { 0.12 };
                    }
                    if light.infrared {
                        let from_middle = (small_as_f32(x - 24) / 24.0).powi(2)
                            + (small_as_f32(y - 13) / 13.0).powi(2);
                        g *= 1.0 - 0.3 * from_middle;
                    }
                    if small_as_f32(x) < 48.0 * light.share_hidden_by_a_lorry {
                        g = 120.0 + 10.0 * noise_from_0_to_1(77, x / 12, y / 9);
                    }
                    g *= light.level;
                    let is_near = y >= 20;
                    g += (200.0 - g) * light.fog * if is_near { 0.85 } else { 1.0 };
                    if light.rain && noise_from_0_to_1(frame ^ 0xAA, x, y / 4) > 0.9 {
                        g += 45.0;
                    }
                    if light.headlights {
                        let far =
                            (small_as_f32(x - 30).powi(2) + small_as_f32(y - 15).powi(2)).sqrt();
                        g += (260.0 - far * 9.0).max(0.0);
                    }
                    g += (noise_from_0_to_1(frame, x, y) - 0.5) * 5.0;
                    grey.push(small_u8(g));
                }
            }
            Picture {
                grey,
                colour: if light.infrared {
                    INFRARED_COLOUR_AFTER_JPEG
                } else {
                    25.0
                },
                source: "test".into(),
                hash: frame,
            }
        }
    }

    fn small_u8(g: f32) -> u8 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let v = g.clamp(0.0, 255.0) as u8;
        v
    }

    pub fn blank(level: f32, frame: u64) -> Picture {
        let grey = (0..27 * 48)
            .map(|i| small_u8(level + (noise_from_0_to_1(frame, i % 48, i / 48) - 0.5) * 5.0))
            .collect();
        Picture {
            grey,
            colour: INFRARED_COLOUR_AFTER_JPEG,
            source: "test".into(),
            hash: frame,
        }
    }

    pub struct Watched {
        pub camera: Camera,
        minute: u32,
        frame: u64,
    }
    impl Watched {
        pub fn from(hour: u32) -> Watched {
            const DAY_TEN: u32 = 10 * 1440;
            Watched {
                camera: Camera::default(),
                minute: DAY_TEN + hour * 60,
                frame: 1000,
            }
        }
        fn when(&self) -> When {
            When {
                time: f64::from(self.minute) * 60.0,
                day: i64::from(self.minute / 1440),
                hour: usize::try_from(self.minute % 1440 / 60).unwrap(),
            }
        }
        pub fn hour(&self) -> u32 {
            self.minute % 1440 / 60
        }
        pub fn look(&mut self, p: impl Fn(u64) -> Picture) -> Seen {
            const MINUTES_BETWEEN_LOOKS: u32 = 3;
            self.look_after(MINUTES_BETWEEN_LOOKS, p)
        }
        fn look_after(&mut self, minutes: u32, p: impl Fn(u64) -> Picture) -> Seen {
            self.minute += minutes;
            self.frame += 1;
            let when = self.when();
            self.camera.look(
                p(self.frame),
                when,
                Look {
                    covered: true,
                    moved: true,
                },
            )
        }
        pub fn see(&mut self, n: usize, scene: &Scene, light: Light) -> Vec<Seen> {
            (0..n)
                .map(|_| self.look(|f| scene.picture(light, f)))
                .collect()
        }
        pub fn days(&mut self, n: usize, scene: &Scene, night: Option<Light>) -> Vec<Seen> {
            const MINUTES_BETWEEN_LOOKS: u32 = 15;
            const LOOKS_A_DAY: usize = 96;
            (0..n * LOOKS_A_DAY)
                .map(|_| {
                    let hour = self.hour();
                    let shadow = i32::try_from(hour).unwrap() * 3;
                    let is_daytime = (6..18).contains(&hour);
                    let light = if is_daytime {
                        Some(Light { shadow, ..DAY })
                    } else {
                        night
                    };
                    self.look_after(MINUTES_BETWEEN_LOOKS, |f| {
                        light.map_or_else(|| blank(6.0, f), |l| scene.picture(l, f))
                    })
                })
                .collect()
        }
    }

    fn quiet(seen: &[Seen]) {
        for (i, s) in seen.iter().enumerate() {
            assert!(
                s.frozen != Some(true)
                    && s.dark != Some(true)
                    && s.covered != Some(true)
                    && s.moved != Some(true),
                "picture {i}: {s:?}"
            );
        }
    }

    const SEEDS: std::ops::Range<u64> = 1..4;

    #[test]
    fn ordinary_days_say_nothing() {
        let lamps = Light {
            only_lamps: true,
            ..DAY
        };
        for seed in SEEDS {
            for night in [Some(NIGHT), Some(lamps), None] {
                let mut w = Watched::from(9);
                quiet(&w.days(3, &Scene::new(seed), night));
            }
        }
    }

    #[test]
    fn weather_and_visitors_say_nothing() {
        let half_hidden_by_a_lorry = Light {
            share_hidden_by_a_lorry: 0.5,
            ..DAY
        };
        let pole_in_the_wind = Light {
            turn: (1, 1),
            ..DAY
        };
        for seed in SEEDS {
            let scene = Scene::new(seed);
            let mut w = Watched::from(9);
            w.days(2, &scene, Some(NIGHT));
            for light in [
                Light { rain: true, ..DAY },
                Light { fog: 0.5, ..DAY },
                Light { fog: 0.8, ..DAY },
                Light { level: 0.4, ..DAY },
                Light { shadow: 20, ..DAY },
                half_hidden_by_a_lorry,
                Light {
                    rain: true,
                    ..NIGHT
                },
                Light {
                    headlights: true,
                    ..NIGHT
                },
                Light {
                    headlights: true,
                    ..DAY
                },
                pole_in_the_wind,
            ] {
                quiet(&w.see(20, &scene, light));
                quiet(&w.see(3, &scene, DAY));
            }
        }
    }

    #[test]
    fn a_turned_camera_is_noticed_and_so_is_its_return() {
        for seed in SEEDS {
            let scene = Scene::new(seed);
            for turn in [(5, 0), (-12, 3), (18, 0), (0, 6), (203, 92)] {
                let mut w = Watched::from(9);
                w.days(2, &scene, Some(NIGHT));
                let seen = w.see(5, &scene, Light { turn, ..DAY });
                assert!(
                    seen[1..].iter().all(|s| s.moved == Some(true)),
                    "{seed} {turn:?} {seen:?}"
                );
                let through_the_night = w.see(40, &scene, Light { turn, ..NIGHT });
                assert!(
                    through_the_night.iter().all(|s| s.moved != Some(false)),
                    "{turn:?}"
                );
                let returned = w.see(3, &scene, DAY);
                assert_eq!(returned[2].moved, Some(false), "{turn:?}");
            }
        }
    }

    #[test]
    fn a_small_turn_is_noticed_on_the_first_day() {
        for seed in SEEDS {
            let scene = Scene::new(seed);
            let mut w = Watched::from(9);
            quiet(&w.see(10, &scene, DAY));
            let seen = w.see(
                3,
                &scene,
                Light {
                    turn: (9, 2),
                    ..DAY
                },
            );
            assert_eq!(seen[2].moved, Some(true), "{seed}");
        }
    }

    #[test]
    fn a_new_view_is_accepted_when_asked_and_after_a_day() {
        let scene = Scene::new(3);
        let turned = Light {
            turn: (14, 0),
            ..DAY
        };
        let mut w = Watched::from(9);
        w.days(2, &scene, Some(NIGHT));
        w.see(3, &scene, turned);
        let mut views = Views(BTreeMap::from([("a".to_owned(), w.camera.clone())]));
        views.accept("a");
        w.camera = views.0.remove("a").unwrap();
        assert_eq!(w.see(2, &scene, turned)[1].moved, Some(false));

        let mut w = Watched::from(9);
        w.days(2, &scene, Some(NIGHT));
        let seen = w.see(490, &scene, turned);
        assert_eq!(seen.iter().filter(|s| s.accepted).count(), 1);
        assert_eq!(seen.last().unwrap().moved, Some(false));
    }

    #[test]
    fn black_all_at_once_at_noon_is_a_fault_on_the_first_day() {
        let scene = Scene::new(4);
        let mut w = Watched::from(12);
        w.see(3, &scene, DAY);
        for _ in 0..3 {
            assert_eq!(w.look(|f| blank(5.0, f)).dark, Some(true));
        }
        assert_eq!(w.see(1, &scene, DAY)[0].dark, Some(false));
    }

    #[test]
    fn black_at_night_is_a_fault_with_infrared() {
        let scene = Scene::new(4);
        let mut w = Watched::from(22);
        w.days(2, &scene, Some(NIGHT));
        assert_eq!(w.hour(), 22);
        assert_eq!(w.look(|f| blank(5.0, f)).dark, Some(true));
    }

    #[test]
    fn black_without_infrared_is_a_fault_from_morning_until_light_returns() {
        let scene = Scene::new(4);
        let mut w = Watched::from(22);
        w.days(2, &scene, None);
        assert_eq!(w.look(|f| blank(5.0, f)).dark, None);
        for _ in 0..(10 * 20) {
            w.look(|f| blank(5.0, f));
        }
        assert_eq!(w.hour(), 8);
        assert_eq!(w.look(|f| blank(5.0, f)).dark, Some(true));
        let looks_through_the_next_night = 14 * 20;
        for _ in 0..looks_through_the_next_night {
            assert_eq!(w.look(|f| blank(5.0, f)).dark, Some(true));
        }
    }

    #[test]
    fn dusk_a_little_earlier_each_day_is_not_a_fault() {
        let scene = Scene::new(5);
        let mut w = Watched::from(9);
        w.days(3, &scene, None);
        let earlier_than_any_dusk_yet = 17;
        while w.hour() != earlier_than_any_dusk_yet {
            w.see(1, &scene, DAY);
        }
        for _ in 0..20 {
            assert_ne!(w.look(|f| blank(8.0, f)).dark, Some(true));
        }
    }

    #[test]
    fn a_covered_lens_is_noticed_even_bright_as_it_is_smooth() {
        for seed in SEEDS {
            let scene = Scene::new(seed);
            let mut w = Watched::from(9);
            w.days(1, &scene, Some(NIGHT));
            for level in [60.0, 130.0, 240.0] {
                let seen = w.look(|f| blank(level, f));
                assert_eq!(seen.covered, Some(true), "{seed} {level}");
                assert_eq!(seen.moved, None);
            }
            let a_hand_lit_by_infrared = |f| {
                let mut p = blank(0.0, f);
                for (i, g) in p.grey.iter_mut().enumerate() {
                    let x = small_as_f32(i32::try_from(i % W).unwrap() - 24);
                    *g = small_u8(230.0 - x * x / 5.0);
                }
                p
            };
            let seen = w.look(a_hand_lit_by_infrared);
            assert_eq!(seen.covered, Some(true), "{seed}");
            assert_eq!(w.see(1, &scene, DAY)[0].covered, Some(false));
        }
    }

    #[test]
    fn the_same_file_again_from_the_same_source_is_frozen() {
        let scene = Scene::new(6);
        let mut w = Watched::from(9);
        w.see(2, &scene, DAY);
        let still = scene.picture(DAY, 5);
        assert_eq!(w.look(|_| still.clone()).frozen, Some(false));
        assert_eq!(w.look(|_| still.clone()).frozen, Some(true));
        let mut from_another_source = still.clone();
        from_another_source.source = "another".into();
        assert_eq!(w.look(|_| from_another_source.clone()).frozen, None);
        assert_eq!(w.look(|_| still.clone()).frozen, Some(true));
        assert_eq!(w.see(1, &scene, DAY)[0].frozen, Some(false));
    }

    #[test]
    fn what_is_usual_is_kept_between_runs() {
        let scene = Scene::new(7);
        let mut w = Watched::from(9);
        w.days(2, &scene, Some(NIGHT));
        let views = Views(BTreeMap::from([("a".to_owned(), w.camera.clone())]));
        let mut back = Views::parse(&views.to_json());
        w.camera = back.0.remove("a").unwrap();
        let moved_while_perch_was_not_running = Light {
            turn: (203, 9),
            ..DAY
        };
        let seen = w.see(3, &scene, moved_while_perch_was_not_running);
        assert_eq!(seen[2].moved, Some(true));
        assert!(Views::parse("nonsense").0.is_empty());
        assert_eq!(
            Views::parse("{\"a\": {\"colour\": [{\"grey\": \"zz\"}]}}").0["a"].views[0].len(),
            0
        );
    }

    fn first_day_with(scene: &Scene) -> Watched {
        let mut w = Watched::from(9);
        quiet(&w.see(10, scene, DAY));
        w
    }

    #[test]
    fn text_the_camera_writes_does_not_hide_a_covered_lens() {
        let mut w = first_day_with(&Scene::new(1));
        let seen = w.look(|f| {
            let mut p = blank(130.0, f);
            for (i, g) in p.grey.iter_mut().enumerate() {
                let (x, y) = (i % W, i / W);
                if !(2..H - 2).contains(&y) && x % 2 == 0 {
                    *g = 255;
                }
            }
            p
        });
        assert_eq!(seen.covered, Some(true));
    }

    #[test]
    fn a_covered_camera_never_seen_in_infrared_loses_its_colours_too() {
        let mut w = first_day_with(&Scene::new(1));
        assert!(w.camera.detail[IN_INFRARED].is_none());
        let covered = w.look(|f| blank(130.0, f));
        assert_eq!(covered.covered, Some(true));
    }

    #[test]
    fn a_lamp_in_view_means_the_lens_is_clear() {
        let mut p = blank(5.0, 1);
        assert!(p.dark());
        let middle = W * H / 2;
        p.grey[middle..middle + GREYS_OF_A_LAMP].fill(200);
        assert!(!p.dark());
    }

    #[test]
    fn fog_hides_the_distance_but_not_what_is_near() {
        for seed in SEEDS {
            let scene = Scene::new(seed);
            let fog = Light { fog: 0.8, ..DAY };
            let seen = first_day_with(&scene).see(5, &scene, fog);
            assert!(seen.iter().all(|s| s.covered == Some(false)), "{seed}");
        }
    }

    #[test]
    fn a_blank_picture_has_too_little_noise_to_be_called_frozen() {
        let mut w = first_day_with(&Scene::new(1));
        let mut still = blank(130.0, 1);
        still.grey.fill(130);
        w.look(|_| still.clone());
        assert_eq!(w.look(|_| still.clone()).frozen, None);
    }

    #[test]
    fn a_new_view_must_be_seen_twice_running() {
        for seed in SEEDS {
            let scene = Scene::new(seed);
            let turned = Light {
                turn: (9, 2),
                ..DAY
            };
            let seen = first_day_with(&scene).see(2, &scene, turned);
            assert_eq!(seen[0].moved, None, "{seed}");
            assert_eq!(seen[1].moved, Some(true), "{seed}");
        }
    }

    #[test]
    fn the_first_infrared_while_moved_is_not_learned() {
        let scene = Scene::new(1);
        let mut w = first_day_with(&scene);
        let turn = (9, 2);
        w.see(3, &scene, Light { turn, ..DAY });
        let seen = w.see(3, &scene, Light { turn, ..NIGHT });
        assert!(seen.iter().all(|s| s.moved.is_none()));
        assert_eq!(w.camera.views[IN_INFRARED], Vec::new());
    }

    #[test]
    fn a_new_view_at_an_hour_never_watched_is_learned() {
        for seed in SEEDS {
            let scene = Scene::new(seed);
            let another_view = Light {
                turn: (203, 92),
                ..DAY
            };
            let mut w = first_day_with(&scene);
            quiet(&w.see(2, &scene, another_view));
            assert_eq!(w.camera.views[IN_COLOUR].len(), 2, "{seed}");
        }
    }

    #[test]
    fn a_lorry_hides_some_parts_and_a_turn_changes_them_all() {
        for seed in SEEDS {
            let scene = Scene::new(seed);
            let usual = structure(&scene.picture(DAY, 1).grey);
            let likeness =
                |light| likeness_in_place(&structure(&scene.picture(light, 2).grey), &usual);
            let lorry = likeness(Light {
                share_hidden_by_a_lorry: 0.5,
                ..DAY
            });
            let turned = likeness(Light {
                turn: (203, 92),
                ..DAY
            });
            assert!(
                lorry.matching_parts >= SAME_VIEW_MATCHING_PARTS,
                "{seed} {lorry:?}"
            );
            assert!(
                turned.matching_parts <= OTHER_VIEW_MATCHING_PARTS,
                "{seed} {turned:?}"
            );
            assert!(turned.overall < OTHER_VIEW_LIKENESS, "{seed} {turned:?}");
        }
    }

    #[test]
    fn the_same_view_in_other_light_is_alike() {
        for seed in SEEDS {
            let scene = Scene::new(seed);
            let usual = structure(&scene.picture(DAY, 1).grey);
            let evening = Light {
                shadow: 24,
                level: 0.5,
                ..DAY
            };
            let now = structure(&scene.picture(evening, 2).grey);
            let likeness = likeness_in_place(&now, &usual);
            assert!(
                likeness.overall >= SAME_VIEW_LIKENESS,
                "{seed} {likeness:?}"
            );
        }
    }

    #[test]
    #[ignore = "prints figures"]
    fn scores_for_choosing_the_thresholds() {
        for (name, light) in [
            ("noon", Light { shadow: 9, ..DAY }),
            (
                "evening",
                Light {
                    shadow: 24,
                    level: 0.5,
                    ..DAY
                },
            ),
            ("rain", Light { rain: true, ..DAY }),
            ("fog 0.8", Light { fog: 0.8, ..DAY }),
            (
                "headlights",
                Light {
                    headlights: true,
                    ..DAY
                },
            ),
            (
                "half hidden",
                Light {
                    share_hidden_by_a_lorry: 0.5,
                    ..DAY
                },
            ),
            ("infrared", NIGHT),
            (
                "turned 5",
                Light {
                    turn: (5, 0),
                    ..DAY
                },
            ),
            (
                "turned 18",
                Light {
                    turn: (18, 0),
                    ..DAY
                },
            ),
            (
                "elsewhere",
                Light {
                    turn: (203, 92),
                    ..DAY
                },
            ),
        ] {
            let (mut same, mut parts, mut found) = (Vec::new(), Vec::new(), Vec::new());
            let mut kept = Vec::new();
            for seed in 1..40 {
                let scene = Scene::new(seed);
                let usual = scene.picture(DAY, 1);
                let now = scene.picture(light, 2);
                let (a, b) = (structure(&now.grey), structure(&usual.grey));
                let s = likeness_in_place(&a, &b);
                same.push(s.overall);
                parts.push(s.matching_parts);
                found.push(likeness_to_one_side(&a, &b));
                kept.push(detail(&now.grey).all / detail(&usual.grey).all);
            }
            let span = |v: &[f32]| {
                let lo = v.iter().copied().fold(f32::MAX, f32::min);
                let hi = v.iter().copied().fold(f32::MIN, f32::max);
                format!("{lo:5.2}..{hi:5.2}")
            };
            println!(
                "{name:12} same {} parts {} elsewhere {} detail {}",
                span(&same),
                span(&parts),
                span(&found),
                span(&kept)
            );
        }
    }
}
