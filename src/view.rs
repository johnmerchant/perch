//! What a camera's picture says about the camera: frozen, black, covered,
//! or no longer pointing where it did. A picture is reduced to `W` by `H`
//! greys and how colourful it is, and compared with what the same camera
//! showed before: structure (each place against its surroundings), never
//! brightness, and infrared pictures only with infrared ones.
//!
//! What is normal is learned, by the hour of the day, so that a camera with
//! no infrared may go dark every night. `watch` decides how long something
//! must last before anyone is told.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub const W: usize = 48;
pub const H: usize = 27;

/// Rows left out at the top and bottom, where cameras write the time and
/// their name: that text stays when the lens is covered.
const MARGIN: usize = 3;
/// Mean colourfulness (largest less smallest of red, green and blue) below
/// which a picture is infrared. JPEG leaves an infrared picture about 1.
const INFRARED: f32 = 4.0;
/// Black: this dark on average, and with next to nothing brighter than
/// `DARK_LIGHTS` (a lamp in view means the lens is clear).
const DARK_MEAN: f32 = 20.0;
const DARK_LIGHTS: u8 = 40;
/// Covered: this share or less of the camera's usual detail, overall and in
/// the most detailed part. Fog hides the distance but not what is near.
const COVERED: f32 = 0.15;
const COVERED_BEST: f32 = 0.25;
/// Below this much detail a picture can't be compared with another.
const LEAST_DETAIL: f32 = 1.5;
/// How alike two pictures are, from -1 to 1. The same view in other light
/// scores above `SAME`; other views score about 0.
const SAME: f32 = 0.4;
const OTHER: f32 = 0.25;
/// The share of the view's parts that still match, for the same reasons: a
/// lorry parked in front hides some of them, a turned camera all.
const PARTS_SAME: f32 = 0.35;
const PARTS_OTHER: f32 = 0.2;
/// A turned camera: the old view found this well, to one side...
const FOUND: f32 = 0.55;
/// ... and this much better than where it should be.
const FOUND_BY: f32 = 0.25;
/// Two pictures in a row must be this alike before the view they show is
/// taken for a new one: rain, snow and headlights are not.
const STEADY: f32 = 0.5;
/// A new view is the usual one after this long (seconds).
const ACCEPT_AFTER: f64 = 86_400.0;
/// Views remembered in each kind of light.
const VIEWS: usize = 6;

/// A camera's picture, made tiny.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// `W * H` greys.
    pub grey: Vec<u8>,
    /// Mean colourfulness.
    pub colour: f32,
    /// Where it came from: only pictures made alike can be told identical.
    pub source: String,
    /// A hash of the file.
    pub hash: u64,
}

impl Picture {
    /// From a picture's file as Frigate sent it.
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
                colour += small(r.max(g).max(b) - r.min(g).min(b));
            }
        }
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut hasher);
        Some(Picture {
            grey,
            colour: colour / small(width * height),
            source: format!("{source} {}", image.height()),
            hash: hasher.finish(),
        })
    }

    fn infrared(&self) -> bool {
        self.colour < INFRARED
    }

    /// The part looked at: without the margins.
    fn middle(&self) -> &[u8] {
        self.grey.get(MARGIN * W..(H - MARGIN) * W).unwrap_or(&[])
    }

    fn mean(&self) -> f32 {
        let m = self.middle();
        m.iter().map(|v| f32::from(*v)).sum::<f32>() / count(m.len())
    }

    fn dark(&self) -> bool {
        let lights = self.middle().iter().filter(|v| **v > DARK_LIGHTS).count();
        self.mean() < DARK_MEAN && lights < 6
    }
}

/// Small whole numbers, exactly.
fn small(n: i32) -> f32 {
    f32::from(i16::try_from(n).unwrap_or(i16::MAX))
}
fn count(n: usize) -> f32 {
    f32::from(u16::try_from(n).unwrap_or(u16::MAX)).max(1.0)
}

/// The parts a picture is judged by: 6 by 3, of 8 by 7 greys.
const PARTS: usize = 18;
fn part(x: usize, y: usize) -> usize {
    ((y - MARGIN) / 7).min(2) * 6 + x / 8
}

/// How much there is to see: overall and in the most detailed part, as each
/// grey's mean difference from its neighbours. Smooth light (a hand lit by
/// infrared) has none.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Detail {
    all: f32,
    best: f32,
}

impl Detail {
    /// An eighth of the way to `now`.
    fn follow(&mut self, now: Detail) {
        self.all += (now.all - self.all) / 8.0;
        self.best += (now.best - self.best) / 8.0;
    }
}

fn detail(grey: &[u8]) -> Detail {
    let at = |x: usize, y: usize| grey.get(y * W + x).map_or(0.0, |v| f32::from(*v));
    let mut sums = [0.0_f32; PARTS];
    let mut counts = [0.0_f32; PARTS];
    for y in MARGIN..H - MARGIN {
        for x in 1..W - 1 {
            let d = (at(x, y) * 4.0 - at(x - 1, y) - at(x + 1, y) - at(x, y - 1) - at(x, y + 1))
                .abs()
                / 4.0;
            sums[part(x, y)] += d;
            counts[part(x, y)] += 1.0;
        }
    }
    let best = sums
        .iter()
        .zip(counts)
        .map(|(s, n)| s / n.max(1.0))
        .fold(0.0, f32::max);
    Detail {
        all: sums.iter().sum::<f32>() / counts.iter().sum::<f32>().max(1.0),
        best,
    }
}

/// Each grey against its surroundings (5 by 5): light and shade over a wide
/// area, and how strong the light is, drop out.
fn structure(grey: &[u8]) -> Vec<f32> {
    let mut out = Vec::with_capacity(W * H);
    for y in 0..H {
        for x in 0..W {
            let (mut sum, mut squares, mut n) = (0.0, 0.0, 0.0);
            for v in y.saturating_sub(2)..(y + 3).min(H) {
                for u in x.saturating_sub(2)..(x + 3).min(W) {
                    let g = grey.get(v * W + u).map_or(0.0, |g| f32::from(*g));
                    sum += g;
                    squares += g * g;
                    n += 1.0;
                }
            }
            let mean: f32 = sum / n;
            let spread = (squares / n - mean * mean).max(0.0).sqrt();
            let own = grey.get(y * W + x).map_or(0.0, |g| f32::from(*g));
            // The 4 keeps noise on a flat wall from looking like detail.
            out.push((own - mean) / (spread + 4.0));
        }
    }
    out
}

/// How alike two structures are where they overlap with `usual` moved by
/// `dx`, `dy`: overall, and the share of the parts with anything in them that
/// match.
fn alike(now: &[f32], usual: &[f32], dx: isize, dy: isize) -> (f32, f32) {
    let mut both = [0.0_f32; PARTS];
    let mut new = [0.0_f32; PARTS];
    let mut old = [0.0_f32; PARTS];
    for y in MARGIN..H - MARGIN {
        let Some(v) = y
            .checked_add_signed(dy)
            .filter(|v| (MARGIN..H - MARGIN).contains(v))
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
    let all = score(both.iter().sum(), new.iter().sum(), old.iter().sum());
    // Parts with nothing in the usual view say nothing.
    let most = old.iter().copied().fold(0.0, f32::max);
    let (mut same, mut parts) = (0.0, 0.0);
    for i in 0..PARTS {
        if old[i] > most * 0.2 {
            parts += 1.0;
            if score(both[i], new[i], old[i]) > SAME {
                same += 1.0;
            }
        }
    }
    (all, same / f32::max(parts, 1.0))
}

/// `alike` where it should be, give or take the shaking of a pole.
fn in_place(a: &[f32], b: &[f32]) -> (f32, f32) {
    let mut best = (-1.0_f32, 0.0_f32);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (all, parts) = alike(a, b, dx, dy);
            best = (best.0.max(all), best.1.max(parts));
        }
    }
    best
}

/// How well `b`'s view is found in `a` off to a side, sharing at least half
/// of it.
fn elsewhere(a: &[f32], b: &[f32]) -> f32 {
    let mut best = -1.0_f32;
    for dy in -8..=8_isize {
        for dx in -20..=20_isize {
            if dx.abs() > 2 || dy.abs() > 2 {
                best = best.max(alike(a, b, dx, dy).0);
            }
        }
    }
    best
}

/// A verdict on one picture: None when it can't say.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    pub frozen: Option<bool>,
    pub dark: Option<bool>,
    pub covered: Option<bool>,
    pub moved: Option<bool>,
    /// A changed view has become the usual one: forget that it moved.
    pub accepted: bool,
}

/// When a picture was taken: seconds, and the local day and hour.
#[derive(Clone, Copy, Debug)]
pub struct When {
    pub time: f64,
    pub day: i64,
    pub hour: usize,
}

/// What to look for, besides a frozen picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub covered: bool,
    /// Not for a camera that turns (PTZ).
    pub moved: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Usual {
    grey: Vec<u8>,
    structure: Vec<f32>,
    matched: f64,
}

/// What one camera usually shows.
#[derive(Clone, Debug, Default)]
pub struct Camera {
    /// Views in colour, and in infrared.
    views: [Vec<Usual>; 2],
    /// Usual detail in each.
    detail: [Option<Detail>; 2],
    /// By hour of the day, the days (today the lowest bit, a week back) it
    /// was light, and dark.
    light: [u8; 24],
    dark: [u8; 24],
    day: i64,
    // Not kept between runs:
    last: Option<(Picture, f64)>,
    files: BTreeMap<String, (u64, f64)>,
    /// It went dark when it should not have.
    blacked_out: bool,
    moved_since: Option<f64>,
}

impl Camera {
    fn new_day(&mut self, day: i64) {
        let passed = u32::try_from((day - self.day).clamp(0, 8)).unwrap_or(8);
        if passed > 0 {
            for d in self.light.iter_mut().chain(&mut self.dark) {
                *d = d.checked_shl(passed).unwrap_or(0);
            }
            self.day = day;
        }
    }

    /// On an earlier day of the last week, was it always light around this
    /// hour? The hours beside it too, as dusk moves from day to day.
    fn usually_light(&self, hour: usize) -> bool {
        [23, 0, 1].iter().all(|k| {
            let h = (hour + k) % 24;
            self.light[h] & !1 != 0 && self.dark[h] & !1 == 0
        })
    }

    /// It has been watched at this hour on an earlier day.
    fn known_hour(&self, hour: usize) -> bool {
        (self.light[hour % 24] | self.dark[hour % 24]) & !1 != 0
    }

    /// Look at a new picture.
    pub fn look(&mut self, p: Picture, when: When, what: Look) -> Seen {
        if p.grey.len() != W * H {
            return Seen::default();
        }
        self.new_day(when.day);
        let hour = when.hour % 24;
        let mut seen = Seen::default();
        let dark = p.dark();
        // Sensors are never still: the same file again, minutes later, is
        // the same frame. (Of a blank picture little noise is left.)
        if !dark && detail(&p.grey).all >= LEAST_DETAIL {
            if let Some((hash, _)) = self.files.get(&p.source) {
                seen.frozen = Some(*hash == p.hash);
            }
            self.files.retain(|_, (_, at)| when.time - *at < 3600.0);
            self.files.insert(p.source.clone(), (p.hash, when.time));
        }
        if what == Look::default() {
            return seen;
        }
        if dark {
            // At night with no infrared, dark is as it should be. Told
            // apart by what this camera did at this hour before, or, on
            // its first day, by going dark all at once around midday.
            let sudden = (10..16).contains(&hour)
                && self
                    .last
                    .as_ref()
                    .is_some_and(|(l, at)| when.time - at < 600.0 && l.mean() > 40.0);
            if self.blacked_out || sudden || self.usually_light(hour) {
                self.blacked_out = true;
                seen.dark = Some(true);
            } else {
                self.dark[hour] |= 1;
            }
        } else {
            self.blacked_out = false;
            self.light[hour] |= 1;
            seen.dark = Some(false);
            self.look_closer(&p, when, what, &mut seen);
        }
        self.last = Some((p, when.time));
        seen
    }

    /// Covered, or moved: for a picture that is not black.
    fn look_closer(&mut self, p: &Picture, when: When, what: Look, seen: &mut Seen) {
        let mode = usize::from(p.infrared());
        let now = detail(&p.grey);
        // In light it has not been seen in, against the other: a covered
        // camera loses its colours too.
        if let Some(usual) = self.detail[mode].or(self.detail[1 - mode]) {
            let blank = now.all < usual.all * COVERED && now.best < usual.best * COVERED_BEST;
            seen.covered = Some(blank && usual.all >= LEAST_DETAIL);
        }
        if seen.covered == Some(true) || now.all < LEAST_DETAIL {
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
            .map(|(i, u)| (i, in_place(&shown, &u.structure)))
            .max_by(|a, b| a.1 .0.total_cmp(&b.1 .0));
        let Some((nearest, (same, parts))) = best else {
            // The first picture in this light. While moved, the change of
            // light says nothing.
            if self.moved_since.is_none() {
                self.remember(mode, p, shown, now, when.time);
            }
            return;
        };
        let parts = known
            .iter()
            .map(|u| in_place(&shown, &u.structure).1)
            .fold(parts, f32::max);
        // Back from having moved takes more than a chance likeness.
        let mostly = match self.moved_since {
            None => parts >= PARTS_SAME,
            Some(_) => parts >= 0.5 && same >= OTHER,
        };
        if same >= SAME || mostly {
            seen.moved = Some(false);
            self.moved_since = None;
            if same >= SAME {
                self.follow(mode, nearest, p, now, when.time);
            }
            return;
        }
        // Not the usual view. Is it a steady one?
        let steady = self.last.as_ref().is_some_and(|(l, _)| {
            l.infrared() == p.infrared() && in_place(&shown, &structure(&l.grey)).0 >= STEADY
        });
        if !steady {
            return;
        }
        // Once moved, the slow search has nothing to add.
        let turned = self.moved_since.is_some()
            || known.iter().any(|u| {
                let found = elsewhere(&shown, &u.structure);
                found >= FOUND && found - same >= FOUND_BY
            });
        let changed = same < OTHER && parts <= PARTS_OTHER;
        if turned || (changed && self.known_hour(when.hour)) {
            let since = *self.moved_since.get_or_insert(when.time);
            if when.time - since >= ACCEPT_AFTER {
                self.accept(p, when.time);
                seen.accepted = true;
            } else {
                seen.moved = Some(true);
            }
        } else if changed {
            // An hour it was never watched at: street lamps, say. Learn it.
            self.remember(mode, p, shown, now, when.time);
        }
    }

    fn remember(&mut self, mode: usize, p: &Picture, shown: Vec<f32>, now: Detail, time: f64) {
        let views = &mut self.views[mode];
        if views.len() >= VIEWS {
            let oldest =
                (0..views.len()).min_by(|a, b| views[*a].matched.total_cmp(&views[*b].matched));
            if let Some(i) = oldest {
                views.remove(i);
            }
        }
        views.push(Usual {
            grey: p.grey.clone(),
            structure: shown,
            matched: time,
        });
        self.detail[mode].get_or_insert(now);
    }

    /// Let a usual view follow the light and the seasons, an eighth at a
    /// time.
    fn follow(&mut self, mode: usize, i: usize, p: &Picture, now: Detail, time: f64) {
        let Some(view) = self.views[mode].get_mut(i) else {
            return;
        };
        for (u, g) in view.grey.iter_mut().zip(&p.grey) {
            let v = (u16::from(*u) * 7 + u16::from(*g) + 4) / 8;
            *u = u8::try_from(v).unwrap_or(u8::MAX);
        }
        view.structure = structure(&view.grey);
        view.matched = time;
        self.detail[mode].get_or_insert(now).follow(now);
    }

    /// The view it has now is the usual one.
    fn accept(&mut self, p: &Picture, time: f64) {
        self.views = Default::default();
        self.detail = Default::default();
        self.moved_since = None;
        let shown = structure(&p.grey);
        self.remember(usize::from(p.infrared()), p, shown, detail(&p.grey), time);
    }

    fn to_json(&self) -> Value {
        let views = |i: usize| -> Vec<Value> {
            self.views[i]
                .iter()
                .map(|u| json!({"grey": hex(&u.grey), "matched": u.matched}))
                .collect()
        };
        let detail = |i: usize| self.detail[i].map(|d| json!([d.all, d.best]));
        json!({
            "colour": views(0), "infrared": views(1),
            "detail": [detail(0), detail(1)],
            "light": self.light, "dark": self.dark, "day": self.day,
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
                        matched: u["matched"].as_f64()?,
                    })
                })
                .take(VIEWS)
                .collect()
        };
        #[allow(clippy::cast_possible_truncation)] // Figures of about 1 to 50.
        let detail = |i: usize| {
            Some(Detail {
                all: v["detail"][i][0].as_f64()? as f32,
                best: v["detail"][i][1].as_f64()? as f32,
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
            detail: [detail(0), detail(1)],
            light: hours("light"),
            dark: hours("dark"),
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

/// Every camera's usual view, kept in a file between runs.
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

    /// The user says the view `camera` has now is right.
    pub fn accept(&mut self, camera: &str) {
        if let Some(c) = self.0.get_mut(camera) {
            if let Some((p, at)) = c.last.clone() {
                c.accept(&p, at);
            } else {
                // Not seen since Perch started: learn from the next one.
                c.views = Default::default();
                c.moved_since = None;
            }
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The world a made-up camera looks at: a street with a house, trees,
    /// a fence and a path, much wider than the picture.
    pub struct Scene {
        seed: u64,
    }

    /// The light and the weather for one picture.
    #[derive(Clone, Copy)]
    pub struct Light {
        /// How far the camera is turned (greys right, and down).
        pub turn: (i32, i32),
        pub level: f32,
        pub infrared: bool,
        /// Where the sun's shadows fall.
        pub shadow: i32,
        pub fog: f32,
        pub rain: bool,
        pub headlights: bool,
        /// Something large parked over this share of the picture's width.
        pub parked: f32,
        /// Only lamps: how a street looks at night with no infrared.
        pub lamps: bool,
    }

    pub const DAY: Light = Light {
        turn: (0, 0),
        level: 1.0,
        infrared: false,
        shadow: 0,
        fog: 0.0,
        rain: false,
        headlights: false,
        parked: 0.0,
        lamps: false,
    };
    pub const NIGHT: Light = Light {
        infrared: true,
        level: 0.8,
        ..DAY
    };

    fn mix(mut n: u64) -> u64 {
        n = (n ^ (n >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        n = (n ^ (n >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        n ^ (n >> 31)
    }
    /// From 0 to 1, always the same for the same place.
    fn noise(seed: u64, x: i32, y: i32) -> f32 {
        let n = mix(seed
            ^ mix(u64::from(x.unsigned_abs()) * 2 + u64::from(x < 0))
            ^ mix(u64::from(y.unsigned_abs()) * 131 + 7 + u64::from(y < 0)));
        f32::from(u16::try_from(n & 0xFFFF).unwrap()) / 65535.0
    }

    impl Scene {
        pub fn new(seed: u64) -> Scene {
            Scene { seed }
        }

        /// What is at a place: how light it is, by day and in infrared
        /// (leaves are dark by day and bright in infrared).
        fn at(&self, x: i32, y: i32, light: Light) -> f32 {
            let s = self.seed;
            // Objects: boxes of 5 by 5 with edges, each its own brightness.
            let (bx, by) = (x.div_euclid(5), y.div_euclid(5));
            let kind = noise(s, bx, by);
            let mut v = 50.0 + 150.0 * noise(s ^ 1, bx, by);
            if kind < 0.4 {
                // Leaves: fine texture.
                let leaf = noise(s ^ 2, x, y);
                v = if light.infrared {
                    150.0 + 90.0 * leaf
                } else {
                    40.0 + 70.0 * leaf
                };
            } else if x.rem_euclid(5) == 0 {
                v *= 0.6;
            }
            // The sun's shadow: a band that moves over the day.
            if !light.infrared && (x + y / 2 + light.shadow).rem_euclid(40) < 9 {
                v *= 0.55;
            }
            v
        }

        pub fn picture(&self, light: Light, frame: u64) -> Picture {
            let mut grey = Vec::new();
            for y in 0..27 {
                for x in 0..48 {
                    let (u, v) = (x + light.turn.0, y + light.turn.1);
                    let mut g = self.at(u, v, light);
                    if light.lamps {
                        let lamp = noise(self.seed ^ 9, u.div_euclid(6), v.div_euclid(6)) > 0.8;
                        g *= if lamp { 0.9 } else { 0.12 };
                    }
                    if light.infrared {
                        // Infrared falls off away from the middle.
                        let far = (small(x - 24) / 24.0).powi(2) + (small(y - 13) / 13.0).powi(2);
                        g *= 1.0 - 0.3 * far;
                    }
                    if small(x) < 48.0 * light.parked {
                        g = 120.0 + 10.0 * noise(77, x / 12, y / 9);
                    }
                    g *= light.level;
                    g += (200.0 - g) * light.fog * if y < 20 { 1.0 } else { 0.85 };
                    if light.rain && noise(frame ^ 0xAA, x, y / 4) > 0.9 {
                        g += 45.0;
                    }
                    if light.headlights {
                        let far = (small(x - 30).powi(2) + small(y - 15).powi(2)).sqrt();
                        g += (260.0 - far * 9.0).max(0.0);
                    }
                    g += (noise(frame, x, y) - 0.5) * 5.0;
                    grey.push(small_u8(g));
                }
            }
            Picture {
                grey,
                colour: if light.infrared { 1.0 } else { 25.0 },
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

    /// Nothing but `level` and noise.
    pub fn blank(level: f32, frame: u64) -> Picture {
        let grey = (0..27 * 48)
            .map(|i| small_u8(level + (noise(frame, i % 48, i / 48) - 0.5) * 5.0))
            .collect();
        Picture {
            grey,
            colour: 1.0,
            source: "test".into(),
            hash: frame,
        }
    }

    /// A camera, watched every three minutes from `hour` on day 10.
    pub struct Watched {
        pub camera: Camera,
        minute: u32,
        frame: u64,
    }
    impl Watched {
        pub fn from(hour: u32) -> Watched {
            Watched {
                camera: Camera::default(),
                minute: 10 * 1440 + hour * 60,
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
            self.look_after(3, p)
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
        /// `n` pictures, and every verdict.
        pub fn see(&mut self, n: usize, scene: &Scene, light: Light) -> Vec<Seen> {
            (0..n)
                .map(|_| self.look(|f| scene.picture(light, f)))
                .collect()
        }
        /// Days of ordinary light: infrared from 18 to 6, or lamps, or
        /// nothing at all. (A picture every quarter of an hour, for speed.)
        pub fn days(&mut self, n: usize, scene: &Scene, night: Option<Light>) -> Vec<Seen> {
            (0..n * 96)
                .map(|_| {
                    let hour = self.hour();
                    let shadow = i32::try_from(hour).unwrap() * 3;
                    let light = if (6..18).contains(&hour) {
                        Some(Light { shadow, ..DAY })
                    } else {
                        night
                    };
                    self.look_after(15, |f| {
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
        let lamps = Light { lamps: true, ..DAY };
        for seed in SEEDS {
            for night in [Some(NIGHT), Some(lamps), None] {
                let mut w = Watched::from(9);
                quiet(&w.days(3, &Scene::new(seed), night));
            }
        }
    }

    #[test]
    fn weather_and_visitors_say_nothing() {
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
                Light { parked: 0.5, ..DAY },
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
                // A pole in the wind.
                Light {
                    turn: (1, 1),
                    ..DAY
                },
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
                // Through the evening, with infrared, and back to day.
                let seen = w.see(40, &scene, Light { turn, ..NIGHT });
                assert!(seen.iter().all(|s| s.moved != Some(false)), "{turn:?}");
                let seen = w.see(3, &scene, DAY);
                assert_eq!(seen[2].moved, Some(false), "{turn:?}");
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
    fn black_by_day_is_a_fault_and_by_night_it_depends() {
        let scene = Scene::new(4);
        // On its first day, at noon.
        let mut w = Watched::from(12);
        w.see(3, &scene, DAY);
        for _ in 0..3 {
            assert_eq!(w.look(|f| blank(5.0, f)).dark, Some(true));
        }
        assert_eq!(w.see(1, &scene, DAY)[0].dark, Some(false));

        // With infrared, black at night is a fault too.
        let mut w = Watched::from(22);
        w.days(2, &scene, Some(NIGHT));
        assert_eq!(w.hour(), 22);
        assert_eq!(w.look(|f| blank(5.0, f)).dark, Some(true));

        // Without, it is not; but in the morning it is.
        let mut w = Watched::from(22);
        w.days(2, &scene, None);
        assert_eq!(w.look(|f| blank(5.0, f)).dark, None);
        for _ in 0..(10 * 20) {
            w.look(|f| blank(5.0, f));
        }
        assert_eq!(w.hour(), 8);
        assert_eq!(w.look(|f| blank(5.0, f)).dark, Some(true));
        // And it stays one through the next night.
        for _ in 0..(14 * 20) {
            assert_eq!(w.look(|f| blank(5.0, f)).dark, Some(true));
        }
    }

    #[test]
    fn dusk_a_little_earlier_each_day_is_not_a_fault() {
        let scene = Scene::new(5);
        let mut w = Watched::from(9);
        w.days(3, &scene, None);
        // The first dark picture comes before 18 for once.
        while w.hour() != 17 {
            w.see(1, &scene, DAY);
        }
        for _ in 0..20 {
            assert_ne!(w.look(|f| blank(8.0, f)).dark, Some(true));
        }
    }

    #[test]
    fn a_covered_lens_is_noticed() {
        for seed in SEEDS {
            let scene = Scene::new(seed);
            let mut w = Watched::from(9);
            w.days(1, &scene, Some(NIGHT));
            for level in [60.0, 130.0, 240.0] {
                let seen = w.look(|f| blank(level, f));
                assert_eq!(seen.covered, Some(true), "{seed} {level}");
                assert_eq!(seen.moved, None);
            }
            // A hand lit by the camera's own infrared: bright, and smooth.
            let seen = w.look(|f| {
                let mut p = blank(0.0, f);
                for (i, g) in p.grey.iter_mut().enumerate() {
                    let x = small(i32::try_from(i % W).unwrap() - 24);
                    *g = small_u8(230.0 - x * x / 5.0);
                }
                p
            });
            assert_eq!(seen.covered, Some(true), "{seed}");
            assert_eq!(w.see(1, &scene, DAY)[0].covered, Some(false));
        }
    }

    #[test]
    fn the_same_file_again_is_frozen() {
        let scene = Scene::new(6);
        let mut w = Watched::from(9);
        w.see(2, &scene, DAY);
        let still = scene.picture(DAY, 5);
        assert_eq!(w.look(|_| still.clone()).frozen, Some(false));
        assert_eq!(w.look(|_| still.clone()).frozen, Some(true));
        // The same from elsewhere (another size) is not compared with it.
        let mut other = still.clone();
        other.source = "elsewhere".into();
        assert_eq!(w.look(|_| other.clone()).frozen, None);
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
        // Moved while Perch was not running.
        let seen = w.see(
            3,
            &scene,
            Light {
                turn: (203, 9),
                ..DAY
            },
        );
        assert_eq!(seen[2].moved, Some(true));
        assert!(Views::parse("nonsense").0.is_empty());
        assert_eq!(
            Views::parse("{\"a\": {\"colour\": [{\"grey\": \"zz\"}]}}").0["a"].views[0].len(),
            0
        );
    }

    /// How far apart the scores are, for choosing the thresholds:
    /// `cargo test scores -- --ignored --nocapture`.
    #[test]
    #[ignore = "prints figures"]
    fn scores() {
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
            ("half hidden", Light { parked: 0.5, ..DAY }),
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
                let s = in_place(&a, &b);
                same.push(s.0);
                parts.push(s.1);
                found.push(elsewhere(&a, &b));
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
