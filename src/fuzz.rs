//! Property tests over random input, for everything that parses what comes
//! from the network or from another process: no input may panic, and the
//! encoders and decoders agree. Deterministic (a fixed seed, no
//! dependencies), so a failure reproduces.

#![allow(clippy::many_single_char_names)]
use crate::{
    cases, chat_object, events, explore_object, faces_object, fmp4, frigate, health, instance,
    live, matroska, model, motion, movement, movement_object, period, preroll, proxy, timeline,
    view, watch,
};
use serde_json::{json, Map, Value};

const ROUNDS: usize = 3000;

/// xorshift64*: enough randomness for tests.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % (n as u64)).unwrap()
    }
    /// From 0 to 1.
    fn unit(&mut self) -> f64 {
        f64::from(u32::try_from(self.next() % 1_000_000).unwrap()) / 1e6
    }
    fn chance(&mut self, one_in: usize) -> bool {
        self.below(one_in) == 0
    }

    /// Text that leans on the characters parsers care about.
    fn text(&mut self) -> String {
        const PIECES: &[&str] = &[
            "a",
            "Z",
            "0",
            " ",
            "%",
            "%2",
            "%G",
            "%41",
            "/",
            ":",
            "_",
            "-",
            ".",
            "&",
            "=",
            "?",
            "#",
            "[",
            "]",
            "{",
            "}",
            "\"",
            "\\",
            "\n",
            "\r",
            "\0",
            "é",
            "🐦",
            "ON",
            "OFF",
            "[attached_event:",
            "]\n\n",
            "activate",
            "status",
            "command",
            "expanded",
            "camera",
            "reviewed",
            "all",
            "motion",
            "detect/state",
            "front_door",
            "null",
            "1e999",
            "-0",
        ];
        let n = self.below(12);
        (0..n).map(|_| PIECES[self.below(PIECES.len())]).collect()
    }

    fn number(&mut self) -> Value {
        match self.below(6) {
            0 => json!(0),
            1 => json!(-1),
            2 => json!(i64::MAX),
            3 => json!(f64::MAX),
            4 => json!(1.5e9),
            _ => json!(self.next() % 1000),
        }
    }

    /// Any JSON, nested a few levels.
    fn value(&mut self, depth: usize) -> Value {
        let pick = if depth == 0 {
            self.below(4)
        } else {
            self.below(6)
        };
        match pick {
            0 => Value::Null,
            1 => Value::Bool(self.chance(2)),
            2 => self.number(),
            3 => Value::String(self.text()),
            4 => Value::Array((0..self.below(4)).map(|_| self.value(depth - 1)).collect()),
            _ => {
                let mut m = Map::new();
                for _ in 0..self.below(5) {
                    m.insert(self.key(), self.value(depth - 1));
                }
                Value::Object(m)
            }
        }
    }

    /// Keys Frigate uses, so random values land where the parsers look.
    fn key(&mut self) -> String {
        const KEYS: &[&str] = &[
            "id",
            "camera",
            "cameras",
            "start_time",
            "end_time",
            "severity",
            "data",
            "objects",
            "zones",
            "audio",
            "metadata",
            "title",
            "shortSummary",
            "has_been_reviewed",
            "type",
            "before",
            "after",
            "live",
            "streams",
            "ui",
            "order",
            "dashboard",
            "friendly_name",
            "enabled_in_config",
            "onvif",
            "host",
            "genai",
            "provider",
            "roles",
            "track",
            "semantic_search",
            "enabled",
            "last24Hours",
            "total_alert",
            "reviewed_alert",
            "role",
            "content",
            "tool_calls",
            "tool_call_id",
            "function",
            "name",
            "results",
            "sub_label",
            "topic",
            "payload",
            "message",
            "detail",
            "camera_groups",
            "camera_fps",
            "wide",
            "picture",
            "brightness",
            "contrast",
            "saturation",
            "label",
            "path_data",
            "class_type",
            "timestamp",
            "box",
            "score",
            "has_clip",
        ];
        if self.chance(8) {
            self.text()
        } else {
            KEYS[self.below(KEYS.len())].to_owned()
        }
    }

    /// `template` with random parts swapped in.
    fn mutate(&mut self, mut v: Value) -> Value {
        for _ in 0..self.below(8) {
            let mut path = String::new();
            let mut at = &v;
            for _ in 0..self.below(5) {
                let Value::Object(m) = at else { break };
                let Some(k) = m.keys().nth(self.below(m.len().max(1))) else {
                    break;
                };
                path.push('/');
                path.push_str(&k.replace('~', "~0").replace('/', "~1"));
                at = &m[k];
            }
            let new = if self.chance(3) {
                self.number()
            } else {
                self.value(2)
            };
            if let Some(slot) = v.pointer_mut(&path) {
                *slot = new;
            }
        }
        v
    }

    /// A Frigate-shaped object with random parts swapped in.
    fn frigate_like(&mut self) -> Value {
        let mut v = json!({
            "cameras": {"front_door": {"friendly_name": "Front", "ui": {"order": 1},
                "live": {"streams": {"Main": "front_main", "Sub": "front_sub"}},
                "zones": {"porch": {}}, "objects": {"track": ["person"]}}},
            "type": "update",
            "before": {"severity": "detection"},
            "after": {"id": "1", "camera": "front_door", "start_time": 10.0,
                      "severity": "alert", "data": {"objects": ["person"]}},
            "genai": {"provider": "openai"},
            "last24Hours": {"total_alert": 3, "reviewed_alert": 1},
        });
        for _ in 0..self.below(6) {
            // A path to somewhere inside, then something else there.
            let mut path = String::new();
            let mut at = &v;
            for _ in 0..self.below(4) {
                let Value::Object(m) = at else { break };
                let Some(k) = m.keys().nth(self.below(m.len().max(1))) else {
                    break;
                };
                path.push('/');
                path.push_str(k);
                at = &m[k];
            }
            let new = self.value(2);
            if let Some(slot) = v.pointer_mut(&path) {
                *slot = new;
            }
        }
        v
    }
}

fn rng() -> Rng {
    Rng(0x5EED_CAFE_F00D_0001)
}

/// What Perch wrote down of the cameras' usual views, damaged.
#[test]
fn usual_views_from_anything() {
    let mut r = Rng(0x5EE5);
    let look = view::Look {
        covered: true,
        moved: true,
    };
    for i in 0..40 {
        let kept = json!({"front": {
            "colour": [{"grey": "7f".repeat(view::W * view::H), "matched": 1.0}],
            "infrared": [], "detail": [[5.0, 9.0], null],
            "light": [1, 2, 3], "dark": [], "day": 20_000, "movedSince": null,
        }});
        let mut views = view::Views::parse(&r.mutate(kept).to_string());
        for n in 0..4 {
            let picture = view::Picture {
                grey: (0..view::W * view::H)
                    .map(|_| u8::try_from(r.below(256)).unwrap())
                    .collect(),
                colour: 20.0,
                source: String::new(),
                hash: n,
            };
            let when = view::When {
                time: f64::from(i) * 180.0,
                day: i64::from(i) * 5 - 20,
                hour: r.below(30),
            };
            views.look("front", picture, when, look);
        }
        let _ = view::Views::parse(&views.to_json());
    }
}

#[test]
fn frigate_data_never_panics() {
    let mut r = rng();
    for _ in 0..ROUNDS {
        let v = if r.chance(2) {
            r.frigate_like()
        } else {
            r.value(4)
        };
        let text = v.to_string();
        let config = frigate::Config::parse(&text);
        let _ = (
            config.cameras(),
            config.labels(),
            config.zones(""),
            config.genai_roles(),
        );
        for c in config.cameras() {
            let _ = (
                config.live_stream_for(&c, "auto", r.chance(2)),
                config.camera_name(&c),
            );
        }
        let update: model::ReviewUpdate = model::from_value(&v);
        let _ = frigate::worth_notifying(&update, true, true, &[]);
        let _ = frigate::tray_item(&update.after, "", "Motion", "", "");
        let _ = frigate::review_clip_path(&update.after, 0.0);
        let _ = frigate::unreviewed(&v);
        let _ = frigate::review_row(&config, &v, "Motion");
        let _ = frigate::label_rows(&config, &v);
        let list = model::reviews(&v);
        let _ = (
            frigate::unreviewed_ids(&list),
            frigate::next_review_start(&list, 5.0, -1),
        );
        let _ = (
            frigate::sub_label(&v),
            frigate::texts(&v),
            frigate::query(&v),
        );
        let mut items = frigate::items(&v);
        let n = items.len();
        frigate::sort_by(&mut items, &r.key(), r.chance(2));
        assert_eq!(items.len(), n);
        let _ = frigate::error_message(&text);
        let topic = if r.chance(2) {
            r.text()
        } else {
            "front_door/motion".to_owned()
        };
        let _ = frigate::event(&config, &topic, &text);
    }
}

#[test]
fn chat_never_panics() {
    let mut r = rng();
    for _ in 0..ROUNDS {
        let chain: Vec<Value> = (0..r.below(6)).map(|_| r.value(3)).collect();
        let _ = chat_object::rows(&chain, r.chance(2), &r.text(), &r.text());
        let t = r.text();
        let (text, id) = chat_object::split_attached(&t);
        assert!(t.ends_with(text) && (id.is_empty() || t.contains(id)));
    }
}

#[test]
fn socket_messages_never_panic() {
    let mut r = rng();
    for _ in 0..ROUNDS {
        let _ = events::parse(&r.text());
        let _ = events::parse(&r.value(3).to_string());
    }
}

#[test]
fn other_copies_only_get_safe_commands() {
    let mut r = rng();
    for _ in 0..ROUNDS {
        let line = r.text();
        if let Some(instance::Request::Command(name, arg)) = instance::parse(&line) {
            assert!(instance::COMMANDS.contains(&name.as_str()));
            assert!(instance::valid_argument(&arg), "{arg:?} from {line:?}");
        }
    }
}

#[test]
fn encodings_round_trip() {
    let mut r = rng();
    for _ in 0..ROUNDS {
        let s = r.text();
        assert_eq!(proxy::percent_decode(&proxy::percent_encode(&s)), s);
        assert_eq!(proxy::percent_decode(&frigate::encode(&s)), s);
        let _ = proxy::percent_decode(&s);
        // Every value in a query string comes back as it went in.
        let (k, v) = (r.key(), r.text());
        let q = frigate::query(&json!({ k.clone(): v.clone() }));
        if v.is_empty() || v == "all" {
            assert_eq!(q, "");
        } else {
            let (qk, qv) = q[1..].split_once('=').unwrap();
            assert_eq!(
                (proxy::percent_decode(qk), proxy::percent_decode(qv)),
                (k, v)
            );
        }
    }
}

#[test]
fn muted_cameras_toggle() {
    let mut r = rng();
    for _ in 0..ROUNDS {
        let cams: Vec<String> = (0..r.below(4)).map(|i| format!("cam{i}")).collect();
        let list = cams.join(",");
        let cam = format!("cam{}", r.below(6));
        assert!(frigate::muted(&frigate::with_muted(&list, &cam, true)).contains(&cam));
        assert!(!frigate::muted(&frigate::with_muted(&list, &cam, false)).contains(&cam));
    }
}

/// A time somewhere around now, or something odd.
fn time(r: &mut Rng) -> f64 {
    match r.below(12) {
        0 => f64::NAN,
        1 => f64::INFINITY,
        2 => -1.0,
        3 => 0.0,
        #[allow(clippy::cast_precision_loss)]
        _ => 1.7e9 + (r.next() % 400_000) as f64 - 200_000.0,
    }
}

#[test]
#[allow(clippy::cast_precision_loss)]
fn timeline_window_stays_in_bounds() {
    use timeline::{Bounds, Window, MAX_SPAN, MIN_SPAN};
    let mut r = rng();
    let bounds = Bounds {
        now: 1.7e9,
        day_end: 1.7e9 + 20_000.0,
    };
    let ok = |w: Window| {
        w.span >= MIN_SPAN
            && w.span <= MAX_SPAN
            && w.start >= 0.0
            && w.end() <= bounds.limit(w.span) + 1e-6
    };
    for _ in 0..ROUNDS {
        let mut w = Window {
            start: time(&mut r),
            span: (r.next() % 200_000) as f64,
        }
        .clamped(bounds);
        assert!(ok(w), "{w:?}");
        for _ in 0..8 {
            let anchor = (r.next() % 1001) as f64 / 1000.0;
            let before = w;
            w = match r.below(5) {
                0 => {
                    let factor = (r.next() % 400) as f64 / 100.0;
                    let z = w.zoomed(factor, anchor, bounds);
                    // The anchored moment stays put unless a limit moved it.
                    let at = before.start + anchor * before.span;
                    let span = (before.span * factor).clamp(MIN_SPAN, MAX_SPAN);
                    if factor > 0.0
                        && (z.span - span).abs() < 1e-9
                        && at - anchor * span <= bounds.limit(span) - span
                        && at - anchor * span >= 0.0
                    {
                        assert!(
                            (z.start + anchor * z.span - at).abs() < 1e-3,
                            "{before:?} {z:?}"
                        );
                    }
                    z
                }
                1 => w.panned(time(&mut r) - 1.7e9, bounds),
                2 => w.followed(time(&mut r), time(&mut r), bounds),
                3 => w.revealing(time(&mut r), bounds),
                _ => w,
            };
            assert!(ok(w), "{before:?} -> {w:?}");
        }
    }
}

#[test]
#[allow(clippy::cast_precision_loss)]
fn timeline_ticks_and_cards_hold_together() {
    use timeline::{Item, Window, DAY};
    let mut r = rng();
    for _ in 0..ROUNDS {
        let w = Window {
            start: time(&mut r),
            span: (r.next() % 100_000) as f64 + 1.0,
        };
        let width = (r.next() % 4000) as f64;
        let day = (w.start / DAY).floor() * DAY;
        let ticks = timeline::ticks(w, width, &[day, day + DAY, day + 2.0 * DAY]);
        assert!(ticks.len() <= 400);
        assert!(ticks.windows(2).all(|p| p[0].time < p[1].time));
        assert!(ticks.iter().all(|t| t.time >= w.start && t.time <= w.end()));

        let items: Vec<Item> = (0..r.below(30))
            .map(|i| {
                let start = time(&mut r);
                Item {
                    id: i.to_string(),
                    camera: "a".into(),
                    start,
                    end: if r.chance(5) {
                        f64::NAN
                    } else {
                        start + (r.next() % 600) as f64
                    },
                    alert: r.chance(2),
                    labels: vec![r.text()],
                    zones: vec![],
                    thumb: String::new(),
                }
            })
            .collect();
        let room = (r.next() % 1000) as f64;
        let alerts = r.chance(2);
        let detections = r.chance(2);
        let shown: Vec<Item> = timeline::shown(&items, alerts, detections)
            .cloned()
            .collect();
        let cards = timeline::cards(&shown, room);
        // Every shown item is in exactly one card, and cards don't overlap.
        let finite = shown.iter().filter(|i| i.start.is_finite()).count();
        assert_eq!(cards.iter().map(|c| c.count).sum::<usize>(), finite);
        assert!(cards
            .windows(2)
            .all(|p| p[1].start >= p[0].end.max(p[0].start + room)));
        assert!(cards.iter().all(|c| c.end >= c.start));
        let (a, d) = timeline::counts(&items, w);
        assert!(a + d <= items.len());

        let activity: Vec<(f64, f64)> = items.iter().map(|i| (i.start, i.end)).collect();
        let position = time(&mut r);
        if let Some(t) = timeline::quiet_skip(position, &activity, time(&mut r), time(&mut r)) {
            assert!(t >= position + timeline::MIN_SKIP, "{position} -> {t}");
        }
    }
}

#[test]
fn timeline_parsing_never_panics() {
    let mut r = rng();
    for _ in 0..ROUNDS {
        let path = format!("/api/review/activity/motion?{}", r.text());
        if let Some((from, to, scale)) = timeline::query_range(&path) {
            let m = timeline::motion(&r.value(3), from, to, scale);
            assert!(m.spans.windows(2).all(|p| p[0].1 < p[1].0));
        }
        let _ = timeline::previews_supported(&r.text());
        let review: model::Review = model::from_value(&r.value(3));
        let _ = timeline::Item::from_review(&review, &r.text(), 1.7e9);
    }
}

#[test]
fn live_grid_never_panics() {
    let mut r = rng();
    for _ in 0..ROUNDS {
        let v = if r.chance(2) {
            r.frigate_like()
        } else {
            r.value(4)
        };
        let config = frigate::Config::parse(&v.to_string());
        let cameras = config.cameras();
        let groups = live::groups(&v);
        let group = groups.first().map(|g| g.name.clone()).unwrap_or_default();
        let members = live::members(&cameras, &groups, &group);
        // An arrangement from anything, and back the same.
        let arrangement = live::Arrangement::parse(&r.value(3).to_string());
        assert_eq!(
            live::Arrangement::parse(&arrangement.to_json()),
            arrangement
        );
        let order = arrangement.arranged(&group, &members);
        assert_eq!(order.len(), members.len());
        let columns = i32::try_from(r.below(6)).unwrap();
        let aspects = live::aspects(&v);
        let tiles: Vec<live::Tile> = order
            .iter()
            .map(|c| {
                let aspect = match r.below(6) {
                    0 => f64::NAN,
                    1 => -1.0,
                    2 => r.unit() * 1e9,
                    3 => r.unit() / 1e9,
                    _ => aspects.get(c).copied().unwrap_or(0.0),
                };
                live::Tile::new(aspect, arrangement.wide.contains(c))
            })
            .collect();
        let room = live::Room {
            width: 1.0 + r.unit() * 4000.0,
            height: r.unit() * 3000.0,
            margin: r.unit() * 20.0,
            min_width: r.unit() * 600.0,
        };
        let cells = live::layout(&tiles, columns, room);
        assert_eq!(cells.len(), tiles.len());
        // Every tile has a size, and stays inside a grid that has room for
        // the margins.
        let roomy = tiles
            .iter()
            .fold(room.width, |left, _| left - 2.0 * room.margin)
            > 1.0;
        for c in &cells {
            assert!(c.width > 0.0 && c.height > 0.0 && c.y.is_finite());
            assert!(c.x >= 0.0 && (!roomy || c.x + c.width <= room.width + 0.01));
        }
        if !order.is_empty() {
            let from = r.below(order.len());
            let to = live::drop_index(
                &cells,
                from,
                (r.unit() * 6.0 - 3.0) * room.width,
                (r.unit() * 6.0 - 3.0) * room.width,
            );
            if let Some(to) = to {
                assert!(to < order.len());
                assert_eq!(live::moved(&order, from, to).len(), order.len());
            }
        }
        let mut activity = live::Activity::default();
        for item in frigate::items(&v) {
            activity.see(&item);
        }
        activity.see(&v["after"]);
        let _ = activity.text("front_door", r.unit() * 1e6, "Motion");
        let _ = live::status(&v, &v, "front_door");
        // Zoom and pan stay inside the picture, whatever comes.
        let mut view = live::View::default();
        for _ in 0..5 {
            let (w, h) = (r.unit() * 2000.0, r.unit() * 1000.0);
            view = if r.chance(2) {
                view.zoom_at(r.unit() * 20.0, r.unit() * w, r.unit() * h, w, h)
            } else {
                view.dragged(r.unit() * 4000.0 - 2000.0, r.unit() * 4000.0 - 2000.0, w, h)
            };
            assert!((1.0..=live::MAX_ZOOM).contains(&view.zoom));
            let half = 0.5 / view.zoom;
            assert!(view.cx >= half - 1e-9 && view.cx <= 1.0 - half + 1e-9);
            assert!(view.cy >= half - 1e-9 && view.cy <= 1.0 - half + 1e-9);
        }
    }
}

/// Something shaped like a list of exports, cases, recordings or motion
/// search results, with random parts.
fn listish(r: &mut Rng) -> Value {
    const KEYS: &[&str] = &[
        "id",
        "name",
        "camera",
        "date",
        "in_progress",
        "video_path",
        "thumb_path",
        "export_case",
        "export_case_id",
        "start_time",
        "end_time",
        "timestamp",
        "change_percentage",
        "region",
        "x",
        "w",
    ];
    let items = (0..r.below(6))
        .map(|_| {
            let mut m = Map::new();
            for _ in 0..r.below(8) {
                let key = KEYS[r.below(KEYS.len())].to_owned();
                let value = if r.chance(2) { r.number() } else { r.value(2) };
                m.insert(key, value);
            }
            Value::Object(m)
        })
        .collect();
    if r.chance(10) {
        r.value(3)
    } else {
        Value::Array(items)
    }
}

#[test]
fn exports_cases_and_motion_never_panic() {
    let mut r = rng();
    for _ in 0..ROUNDS {
        let exports = cases::parse_list::<cases::Export>(&listish(&mut r));
        let found = cases::parse_list::<cases::Case>(&listish(&mut r));
        let filter = r.text();
        let rows = cases::rows(&exports, &found, &filter);
        assert!(rows.len() <= exports.len());
        let filters = cases::filters(&exports, &found, "All", "Unfiled");
        assert_eq!(filters[0]["count"], exports.len());
        let _ = cases::choices(&found, "None");
        for (_, name) in cases::case_files(&exports, &filter, &std::collections::BTreeSet::new()) {
            assert!(
                !name.contains('/')
                    && std::path::Path::new(&name)
                        .extension()
                        .is_some_and(|e| e == "mp4")
            );
        }

        let (a, b) = (
            r.number().as_f64().unwrap_or(0.0),
            r.number().as_f64().unwrap_or(0.0),
        );
        let c = cases::coverage(&listish(&mut r), a, b);
        assert!(
            c.covered >= 0.0 && c.covered <= c.length * (1.0 + 1e-9) + 1e-6,
            "{c:?}"
        );
        let _ = c.state();

        let status: motion::Status = model::from_value(&r.value(3));
        let _ = (status.finished(), status.failure());
        let _ = motion::rows(&r.text(), status.results.as_deref().unwrap_or_default());

        let text = if r.chance(2) {
            listish(&mut r).to_string()
        } else {
            r.text()
        };
        for p in motion::presets(&text) {
            let g = p.region;
            assert!(g.x >= 0.0 && g.y >= 0.0 && g.x + g.w <= 1.0 + 1e-9 && g.y + g.h <= 1.0 + 1e-9);
        }
        let _ = motion::without_preset(&text, i32::try_from(r.below(4)).unwrap_or(0) - 1);
        let g = motion::Region::between(a, b, r.number().as_f64().unwrap_or(0.0), f64::NAN);
        assert!(g.w <= 1.0 && g.h <= 1.0 && g.x >= 0.0);

        let _ = period::period(&r.text(), &r.text(), &r.text());
        let _ = cases::version_at_least(&r.text(), 0, 18);
    }
}

#[test]
fn explore_and_faces_never_panic() {
    let mut r = rng();
    for _ in 0..ROUNDS {
        let v = r.value(3);
        let _ = frigate::plate(&v);
        let s = frigate::event_score(&v);
        assert!(s.is_finite() && s >= 0.0);
        let _ = frigate::event_duration(&v);
        let _ = faces_object::last_seen(&v);
        if let Value::Object(m) = &v {
            for n in faces_object::names(m) {
                let _ = faces_object::person(m, &n, &(0.0, String::new()));
            }
            let _ = faces_object::unknown_faces(m);
        }
        let name = r.text();
        let u = faces_object::unknown_face(&name);
        assert!(u["time"].as_f64().is_some_and(f64::is_finite));
        assert!(u["score"].as_f64().is_some_and(f64::is_finite));
        let _ = faces_object::at_least(&name, 0, 18);
        let _ = faces_object::failure(i32::try_from(r.below(600)).unwrap(), &name);
        // Every filter comes back as it went in.
        let f = explore_object::Filters {
            camera: r.text(),
            plate: r.text(),
            ..explore_object::Filters::default()
        };
        let p = explore_object::path(&f, explore_object::span(0.0, 1, 1e9), r.below(500));
        let query = p.split_once('?').map_or("", |(_, q)| q);
        for (k, want) in [
            ("cameras", &f.camera),
            ("recognized_license_plate", &f.plate),
        ] {
            let got = query
                .split('&')
                .find_map(|kv| kv.strip_prefix(&format!("{k}=")))
                .map(proxy::percent_decode);
            if want.is_empty() || want == "all" {
                assert_eq!(got, None);
            } else {
                assert_eq!(got.as_deref(), Some(want.as_str()));
            }
        }
    }
}

#[test]
fn server_stats_never_panic() {
    let mut r = rng();
    let template = json!({
        "cameras": {"front": {"camera_fps": 5.0, "process_fps": "5", "detection_fps": 1,
                              "skipped_fps": 0, "pid": 10, "capture_pid": "11", "ffmpeg_pid": 12,
                              "audio_dBFS": -40, "connection_quality": "fair"}},
        "detectors": {"coral": {"inference_speed": 8.0, "pid": 30, "temperature": 50}},
        "gpu_usages": {"gpu": {"gpu": "40%", "mem": "-%", "temp": "None"}},
        "npu_usages": {"npu": {"npu": 3.0, "mem": "-%"}},
        "cpu_usages": {"frigate.full_system": {"cpu": "20", "mem": "40"}, "11": {"cpu": "1", "cmdline": "/usr/bin/x y"}},
        "embeddings": {"face_recognition_speed": 9.5, "face_recognition": 1, "x_classification_speed": 3},
        "processes": {"output": {"pid": 11}, "go2rtc": {"pid": "12"}},
        "service": {"uptime": 5, "version": "0.18.4", "latest_version": "0.18.4", "last_updated": 100,
                    "storage": {health::RECORD_DIR: {"total": 100.0, "used": 50.0, "free": 50.0}}},
    });
    let mut history = health::History::default();
    let mut monitor = health::Monitor::default();
    let mut watch = watch::Watch::default();
    watch.set_checks(watch::Checks {
        server: true,
        frames: true,
        ..watch::Checks::default()
    });
    for i in 0..ROUNDS {
        let stats = if r.chance(4) {
            r.value(4)
        } else {
            r.mutate(template.clone())
        };
        let config = if r.chance(2) {
            r.frigate_like()
        } else {
            r.value(3)
        };
        let cameras = health::Cameras::new(&config, &r.value(3));
        let since = std::collections::BTreeMap::new();
        let rows = health::camera_rows(&stats, &cameras, &since, 0.0);
        let _ = health::overview(&stats, &rows);
        let _ = health::enrichments(&stats, &history);
        let _ = health::processes(&stats, &cameras);
        let summary = r.mutate(json!([{"day": "2026-12-25", "events": 1, "hours": [{"hour": "03", "duration": 9, "motion": 2}]}]));
        let _ = crate::recorded::hours(&summary, "2026-12-25");
        let _ = crate::recorded::days(&r.mutate(json!({"2026-12-20": true, "2026-12-25": true})));
        let answer =
            r.mutate(json!({"Front": {"usage": 10.0, "bandwidth": 2.0}, "back": {"usage": null}}));
        let _ = health::storage(&answer, &stats, &cameras);
        if let Some(s) = health::sample(&stats) {
            history.push(s);
        }
        let offline = health::offline_cameras(&stats, &cameras);
        #[allow(clippy::cast_precision_loss)]
        let now = i as f64;
        monitor.cameras(now, &offline);
        watch.look(now);
        watch.stats(now * 15.0, &stats, &cameras);
        let problems = watch.problems(now * 15.0, &cameras);
        let _ = watch::summary(&problems);
        let _ = watch.notices(now * 15.0, r.chance(2), &cameras);
        let _ = monitor.storage(health::recordings_space(&stats).map(|s| s.0), 1.0);
        // Charts of anything are drawable: never NaN or infinite.
        let series = health::series(&r.value(2));
        let svg = health::chart_svg(&series, 0.0, 100.0, 20.0, "#000000");
        assert!(!svg.contains("NaN") && !svg.contains("inf"), "{svg}");
    }
    let load = history.load_chart(100.0, 40.0, ["#000000"; 3]);
    assert!(!load.contains("NaN") && !load.contains("inf"), "{load}");
    let values = health::series(&history.to_value()["cpu"]);
    let svg = health::chart_svg(&values, 100.0, 100.0, 20.0, "#000000");
    assert!(!svg.contains("NaN") && !svg.contains("inf"), "{svg}");
}

#[test]
fn movement_never_panics() {
    let mut r = rng();
    let sizes = [0.0, -1.0, 640.0, f64::NAN, f64::INFINITY, f64::MAX];
    for _ in 0..ROUNDS {
        // Events with paths that are nearly right, and anything at all.
        let mut event = json!({"id": "a", "label": "person", "start_time": 3600.0,
            "data": {"path_data": [[[0.1, 0.2], 3600.0], [[0.5, 0.5], 3601.0]]}});
        for _ in 0..r.below(4) {
            let slot = match r.below(4) {
                0 => "/data/path_data",
                1 => "/data/path_data/0",
                2 => "/data/path_data/0/0",
                _ => "/start_time",
            };
            let new = r.value(3);
            if let Some(v) = event.pointer_mut(slot) {
                *v = new;
            }
        }
        let events = Value::Array(vec![event, r.value(3), r.frigate_like()]);
        let tracks = movement::tracks(&events);
        let timeline = if r.chance(2) {
            json!([{"timestamp": r.number(), "class_type": r.text(),
                    "data": {"box": r.value(2), "score": r.number(), "zones": r.value(2)}}])
        } else {
            r.value(3)
        };
        let size = (sizes[r.below(sizes.len())], sizes[r.below(sizes.len())]);
        let colours = r.text();
        for view in ["tracks", "labels", "hours", "lifecycle"] {
            #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
            let hours = Some((r.below(30) as i32 - 3, r.below(30) as i32 - 3));
            let filter = movement::Filter {
                day: if r.chance(2) { 0.0 } else { 1.0 },
                hidden: std::iter::once(r.text()).collect(),
                hours,
                hide_stationary: r.chance(2),
            };
            let built = movement_object::build(&movement_object::Inputs {
                view,
                tracks: &tracks,
                timeline: &timeline,
                clip_start: sizes[r.below(sizes.len())],
                filter,
                colours: &colours,
                size,
                now: 3600.0,
            });
            let p = (sizes[r.below(sizes.len())], sizes[r.below(sizes.len())]);
            let _ = movement::nearest(&built.drawn, p, 10.0);
        }
        for t in &tracks {
            assert!(t
                .points
                .iter()
                .all(|p| (0.0..=1.0).contains(&p.x) && (0.0..=1.0).contains(&p.y)));
            let _ = movement::position_at(&t.points, sizes[r.below(sizes.len())]);
        }
        let label = r.text();
        let set = movement::with_colour(&colours, &label, &r.text());
        let _ = movement::colour(&set, &label);
        assert!(movement::valid_colour(&movement::colour(&set, &r.text())).is_some());
    }
}

/// Live video with bytes changed, cut out, repeated and split anywhere:
/// pre-roll's ring stays within its limits, and what it cuts still parses.
#[test]
fn damaged_live_video_never_panics() {
    use fmp4::{sample, Part, Reader};
    use std::io::Read;
    use std::time::Duration;
    let mut r = Rng(0x4d50_3420_4d50_3420);
    for _ in 0..ROUNDS / 3 {
        let mut stream = sample::init(0);
        for n in 0..30_u64 {
            stream.extend(match r.below(12) {
                0 => sample::frame(2, r.next(), 1024, sample::KEY, b"sound"),
                1 => sample::full(u32::try_from(n * 9000).unwrap(), sample::KEY),
                2 => sample::init(1),
                3 => sample::frame(1, r.next(), 9000, sample::KEY, b"leap"),
                _ => sample::video(n, r.below(300)),
            });
        }
        for _ in 0..r.below(5) {
            let at = r.below(stream.len());
            match r.below(3) {
                0 => stream[at] = u8::try_from(r.below(256)).unwrap(),
                1 => {
                    let to = (at + r.below(100)).min(stream.len());
                    stream.drain(at..to);
                }
                _ => stream[at] ^= 0x80,
            }
        }
        let mut repack = matroska::Repack::default();
        for piece in stream.chunks(1 + r.below(700)) {
            if repack.feed(piece.to_vec()).is_none() {
                break;
            }
        }
        let cap = 500 + r.below(6000) as u64;
        let mut ring = preroll::Ring::new(Duration::from_millis(900), cap).unwrap();
        let mut reader = Reader::default();
        let mut now = Duration::ZERO;
        let mut rest = &stream[..];
        while !rest.is_empty() {
            let (piece, more) = rest.split_at(1 + r.below(rest.len().min(700)));
            rest = more;
            now += Duration::from_millis(r.below(200) as u64);
            if reader.feed(piece, |p| ring.push(p, now).unwrap()).is_err() {
                break;
            }
            assert!(ring.len() <= cap);
            if r.chance(10) {
                let after = Duration::from_millis(r.below(500) as u64);
                let Some(clip) = ring.cut(now, after, 0.0).unwrap() else {
                    continue;
                };
                let mut bytes = Vec::new();
                clip.reader(0).read_to_end(&mut bytes).unwrap();
                let mut damaged = false;
                Reader::default()
                    .feed(&bytes, |p| damaged |= p == Part::Damaged)
                    .unwrap();
                assert!(!damaged);
            }
        }
    }
    // Nothing like video at all.
    for _ in 0..ROUNDS {
        let mut reader = Reader::default();
        let junk: Vec<u8> = (0..r.below(200))
            .map(|_| r.next().to_le_bytes()[0])
            .collect();
        let _ = reader.feed(&junk, |_| {});
        let _ = reader.feed(r.text().as_bytes(), |_| {});
    }
}
