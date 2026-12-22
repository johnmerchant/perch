//! What someone typed in KRunner, as Perch reads it: the cameras it names,
//! and, when it plainly names an object or a camera and a time ("person",
//! "car driveway today"), a search of Frigate's tracked objects. A word that
//! means nothing here means the text is not for Perch, so nothing is asked
//! of Frigate for it.

use crate::frigate;
use serde_json::{json, Value};

/// Tracked objects offered for a search.
pub const RESULTS: usize = 5;
/// Cameras offered for a name.
const CAMERAS: usize = 5;
/// Letters a query needs before it says anything.
const LETTERS: usize = 3;

/// What Perch already knows: enough to read a query without asking Frigate.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Known {
    /// Each camera's name and the name it is shown with.
    pub cameras: Vec<(String, String)>,
    /// The labels Frigate tracks.
    pub labels: Vec<String>,
    /// The locale's formats, for Qt's `toString`.
    pub time_format: String,
    pub date_format: String,
}

impl Known {
    pub fn title(&self, camera: &str) -> String {
        self.cameras
            .iter()
            .find(|(name, _)| name == camera)
            .map_or_else(|| frigate::title_words(camera), |(_, title)| title.clone())
    }
}

/// Now, and the days around it. Days are counted from 1970-01-01.
pub struct Calendar<'a> {
    pub now: f64,
    pub today: i64,
    /// A day's local midnight, in Unix seconds.
    pub midnight: &'a dyn Fn(i64) -> f64,
}

impl Calendar<'_> {
    /// From an hour of one day to an hour of another.
    fn hours(&self, (day, hour): (i64, f64), (end_day, end_hour): (i64, f64)) -> Span {
        Span {
            after: (self.midnight)(day) + hour * 3600.0,
            before: (self.midnight)(end_day) + end_hour * 3600.0,
        }
    }

    fn days(&self, first: i64, last: i64) -> Span {
        self.hours((first, 0.0), (last + 1, 0.0))
    }

    fn since(&self, seconds: f64) -> Span {
        Span {
            after: self.now - seconds,
            before: self.now,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub after: f64,
    pub before: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Search {
    /// Any of these; all when empty.
    pub cameras: Vec<String>,
    /// "" for any.
    pub label: String,
    pub span: Option<Span>,
}

impl Search {
    /// The request that answers it, newest first.
    pub fn path(&self) -> String {
        let secs = |v: Option<f64>| v.map_or(Value::Null, |v| json!(frigate::whole_secs(v)));
        let query = frigate::query(&json!({
            "cameras": self.cameras.join(","),
            "labels": self.label,
            "after": secs(self.span.map(|s| s.after)),
            "before": secs(self.span.map(|s| s.before)),
            "limit": RESULTS,
            "include_thumbnails": 0,
        }));
        format!("/api/events{query}")
    }
}

/// A camera the text names.
#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    pub name: String,
    pub title: String,
    /// All of its name was typed, not a part.
    pub whole: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub cameras: Vec<Camera>,
    /// The text asks for a camera's history rather than the camera.
    pub history: bool,
    pub search: Option<Search>,
}

/// Words around a camera's name that ask for what is offered anyway.
const ASKS: &[&str] = &[
    "open", "show", "watch", "view", "live", "camera", "cameras", "cam",
];
const HISTORY: &[&str] = &["history", "recordings", "recording", "footage"];
/// Words in a search that change nothing.
const FILLER: &[&str] = &[
    "a", "an", "the", "at", "on", "in", "by", "near", "from", "since", "seen", "camera", "event",
    "events", "latest", "recent", "last", "find", "show",
];
const WEEKDAYS: &[&str] = &[
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

/// The text's words, in lower case.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Read `text`.
pub fn parse(text: &str, known: &Known, calendar: &Calendar) -> Answer {
    let words = words(text);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    if letters(&words) < LETTERS {
        return Answer::default();
    }
    let mut cameras = cameras_named(&words, known);
    let mut history = false;
    if cameras.is_empty() {
        // "front door history", "open front door".
        let rest: Vec<&str> = words
            .iter()
            .copied()
            .filter(|w| !ASKS.contains(w) && !HISTORY.contains(w))
            .collect();
        if rest.len() < words.len() {
            cameras = cameras_named(&rest, known);
            history = !cameras.is_empty() && words.iter().any(|w| HISTORY.contains(w));
        }
    }
    // "dog house" is the camera of that name, not dogs at a house.
    let named = history || (words.len() > 1 && cameras.iter().any(|c| c.whole));
    let search = if named {
        None
    } else {
        search(&words, known, calendar)
    };
    cameras.sort_by_key(|c| !c.whole);
    cameras.truncate(CAMERAS);
    Answer {
        cameras,
        history,
        search,
    }
}

fn letters(words: &[&str]) -> usize {
    words.iter().map(|w| w.chars().count()).sum()
}

/// The cameras `words` name: each word begins one of the camera's.
fn cameras_named(words: &[&str], known: &Known) -> Vec<Camera> {
    if letters(words) < LETTERS {
        return Vec::new();
    }
    known
        .cameras
        .iter()
        .filter_map(|(name, title)| {
            let (by_title, by_name) = (self::words(title), self::words(name));
            let begins = |w: &&str| {
                by_title
                    .iter()
                    .chain(&by_name)
                    .any(|part| part.starts_with(*w))
            };
            words.iter().all(begins).then(|| Camera {
                name: name.clone(),
                title: title.clone(),
                whole: by_title == words || by_name == words,
            })
        })
        .collect()
}

/// A search, if every word has a meaning in one and it names an object, or
/// a camera and a time.
fn search(words: &[&str], known: &Known, calendar: &Calendar) -> Option<Search> {
    let mut label = None;
    let mut span = None;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < words.len() {
        if span.is_none() {
            if let Some((used, found)) = time(&words[i..], calendar) {
                span = Some(found);
                i += used;
                continue;
            }
        }
        if label.is_none() {
            if let Some((used, found)) = label_at(&words[i..], &known.labels) {
                label = Some(found);
                i += used;
                continue;
            }
        }
        if !FILLER.contains(&words[i]) {
            rest.push(words[i]);
        }
        i += 1;
    }
    let cameras: Vec<String> = if rest.is_empty() {
        Vec::new()
    } else {
        let named = cameras_named(&rest, known);
        // "front door" is that camera, not also "Front Door Path".
        let whole = named.iter().any(|c| c.whole);
        let named: Vec<String> = named
            .into_iter()
            .filter(|c| c.whole || !whole)
            .map(|c| c.name)
            .collect();
        if named.is_empty() {
            return None;
        }
        named
    };
    (label.is_some() || (!cameras.is_empty() && span.is_some())).then(|| Search {
        cameras,
        label: label.unwrap_or_default(),
        span,
    })
}

/// The longest label `words` begin with, and how many words it takes.
fn label_at(words: &[&str], labels: &[String]) -> Option<(usize, String)> {
    labels
        .iter()
        .filter_map(|label| {
            let parts = self::words(label);
            let last = parts.len().checked_sub(1)?;
            let same = words.len() >= parts.len()
                && parts
                    .iter()
                    .zip(words)
                    .enumerate()
                    .all(|(i, (part, word))| part == word || (i == last && is_plural(word, part)));
            same.then(|| (parts.len(), label.clone()))
        })
        .max_by_key(|(used, _)| *used)
}

fn is_plural(word: &str, one: &str) -> bool {
    (one == "person" && word == "people")
        || word
            .strip_prefix(one)
            .is_some_and(|end| end == "s" || end == "es")
}

/// The time `words` begin with, and how many words it takes.
fn time(words: &[&str], calendar: &Calendar) -> Option<(usize, Span)> {
    let today = calendar.today;
    let first = *words.first()?;
    let second = words.get(1).copied().unwrap_or("");
    let third = words.get(2).copied().unwrap_or("");
    // Monday is 0; 1970-01-01 was a Thursday.
    let weekday = (today + 3).rem_euclid(7);
    let part_of = |day: i64, part: &str| match part {
        "morning" => Some(calendar.hours((day, 5.0), (day, 12.0))),
        "afternoon" => Some(calendar.hours((day, 12.0), (day, 18.0))),
        "evening" => Some(calendar.hours((day, 17.0), (day + 1, 0.0))),
        "night" => Some(calendar.hours((day, 18.0), (day + 1, 6.0))),
        _ => None,
    };
    // A day, and perhaps a part of it.
    let day = |used: usize, day: i64| {
        words
            .get(used)
            .and_then(|part| part_of(day, part))
            .map_or_else(|| (used, calendar.days(day, day)), |span| (used + 1, span))
    };
    let on_weekday = |name: &str| {
        let index = WEEKDAYS.iter().position(|d| *d == name)?;
        let ago = (weekday - i64::try_from(index).ok()?).rem_euclid(7);
        Some(today - ago)
    };
    match first {
        "today" => return Some(day(1, today)),
        "yesterday" => return Some(day(1, today - 1)),
        "tonight" => return part_of(today, "night").map(|s| (1, s)),
        "this" if second == "week" => return Some((2, calendar.days(today - weekday, today))),
        "this" => return part_of(today, second).map(|s| (2, s)),
        "last" | "past" => {
            if second == "night" {
                return part_of(today - 1, "night").map(|s| (2, s));
            }
            if second == "week" && first == "last" {
                let monday = today - weekday - 7;
                return Some((2, calendar.days(monday, monday + 6)));
            }
            if let Some(d) = on_weekday(second) {
                return Some(day(2, if d == today { d - 7 } else { d }));
            }
            if let Some(seconds) = unit(second) {
                return Some((2, calendar.since(seconds)));
            }
            if let (Some(n), Some(seconds)) = (count(second), unit(third)) {
                return Some((3, calendar.since(n * seconds)));
            }
            return None;
        }
        _ => {}
    }
    if let Some(d) = on_weekday(first) {
        return Some(day(1, d));
    }
    // "2 days ago"
    if matches!(second, "day" | "days") && third == "ago" {
        let n = first.parse::<u16>().ok()?;
        return Some(day(3, today - i64::from(n)));
    }
    // "2026-12-20", which `words` took apart.
    let date = crate::period::date(&format!("{first}-{second}-{third}"))?;
    (first.len() == 4).then(|| day(3, day_number(date)))
}

fn count(word: &str) -> Option<f64> {
    word.parse::<u16>().ok().filter(|n| *n > 0).map(f64::from)
}

fn unit(word: &str) -> Option<f64> {
    match word {
        "minute" | "minutes" | "min" => Some(60.0),
        "hour" | "hours" => Some(3600.0),
        "day" | "days" => Some(86_400.0),
        "week" | "weeks" => Some(7.0 * 86_400.0),
        _ => None,
    }
}

/// Days from 1970-01-01 to a date of the Gregorian calendar.
pub fn day_number((year, month, day): (i32, u32, u32)) -> i64 {
    // Years from March, so a leap day is the last of its year.
    let (y, m) = (i64::from(year), i64::from(month));
    let y = if m <= 2 { y - 1 } else { y };
    let year_day = (153 * ((m + 9) % 12) + 2) / 5 + i64::from(day) - 1;
    y * 365 + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + year_day - 719_468
}

/// One line of KRunner's list.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// "camera/<name>", "history/<name>" or "event/<id>"; see `chosen`.
    pub id: String,
    pub text: String,
    pub subtext: String,
    pub icon: &'static str,
    /// How well it fits, 0 to 1.
    pub relevance: f64,
    /// It is just what was typed, not a guess at it.
    pub whole: bool,
}

/// The cameras an answer names, each with its history.
pub fn camera_rows(answer: &Answer) -> Vec<Row> {
    let mut rows = Vec::new();
    for (i, camera) in (0u8..).zip(&answer.cameras) {
        let relevance = if camera.whole { 1.0 } else { 0.8 } - f64::from(i) * 0.05;
        let (open, history) = if answer.history {
            (relevance - 0.02, relevance)
        } else {
            (relevance, relevance - 0.02)
        };
        rows.push(Row {
            id: format!("camera/{}", camera.name),
            text: camera.title.clone(),
            subtext: "Open camera".to_owned(),
            icon: "camera-web",
            relevance: open,
            whole: camera.whole,
        });
        rows.push(Row {
            id: format!("history/{}", camera.name),
            text: format!("{} · History", camera.title),
            subtext: "Recordings on the timeline".to_owned(),
            icon: "view-history",
            relevance: history,
            whole: camera.whole,
        });
    }
    rows
}

/// The tracked objects in Frigate's answer, newest first; `when` words a
/// time.
pub fn event_rows(known: &Known, events: &Value, when: &dyn Fn(f64) -> String) -> Vec<Row> {
    (0u8..)
        .zip(frigate::items(events).iter().take(RESULTS))
        .filter_map(|(i, e)| {
            let label = e["label"].as_str()?;
            let text = [
                frigate::label_name(label),
                frigate::sub_label(e),
                frigate::plate(e),
                known.title(e["camera"].as_str().unwrap_or_default()),
            ]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
            Some(Row {
                id: format!("event/{}", e["id"].as_str()?),
                text,
                subtext: when(e["start_time"].as_f64()?),
                icon: frigate::theme_icon(label),
                relevance: 0.7 - f64::from(i) * 0.05,
                whole: false,
            })
        })
        .collect()
}

/// What choosing the line `id` does: one of the app's commands
/// (`instance::COMMANDS`) and its argument.
pub fn chosen(id: &str) -> Option<(&'static str, &str)> {
    let (kind, argument) = id.split_once('/')?;
    let command = ["camera", "history", "event"]
        .into_iter()
        .find(|c| *c == kind)?;
    (!argument.is_empty() && crate::instance::valid_argument(argument))
        .then_some((command, argument))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: f64 = 86_400.0;
    /// Tuesday 2026-12-22, 15:00.
    const TODAY: i64 = 20_809;

    fn known() -> Known {
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        Known {
            cameras: vec![
                pair("front_door", "Front Door"),
                pair("front_path", "Front Path"),
                pair("driveway", "Driveway"),
                pair("cam3", "Dog House"),
            ],
            labels: ["person", "car", "dog", "school_bus"]
                .map(str::to_owned)
                .to_vec(),
            ..Known::default()
        }
    }

    fn read(text: &str) -> Answer {
        let midnight = |day: i64| f64::from(i32::try_from(day).unwrap()) * DAY;
        parse(
            text,
            &known(),
            &Calendar {
                now: midnight(TODAY) + 15.0 * 3600.0,
                today: TODAY,
                midnight: &midnight,
            },
        )
    }

    fn names(answer: &Answer) -> Vec<&str> {
        answer.cameras.iter().map(|c| c.name.as_str()).collect()
    }

    /// A span as days and hours from today's midnight.
    fn hours(text: &str) -> (f64, f64) {
        let span = read(text).search.unwrap().span.unwrap();
        let midnight = f64::from(i32::try_from(TODAY).unwrap()) * DAY;
        (
            (span.after - midnight) / 3600.0,
            (span.before - midnight) / 3600.0,
        )
    }

    #[test]
    fn a_camera_by_its_name_or_part_of_it() {
        assert_eq!(names(&read("driveway")), ["driveway"]);
        assert!(read("Driveway").cameras[0].whole);
        assert_eq!(names(&read("dri")), ["driveway"]);
        assert!(!read("dri").cameras[0].whole);
        assert_eq!(names(&read("front")), ["front_door", "front_path"]);
        assert_eq!(names(&read("front d")), ["front_door"]);
        assert_eq!(names(&read("front_door")), ["front_door"]);
        assert_eq!(names(&read("open front door")), ["front_door"]);
        // None of these asks Frigate anything.
        for text in ["driveway", "front", "front door", "open front door"] {
            assert_eq!(read(text).search, None, "{text}");
        }
    }

    #[test]
    fn a_cameras_history() {
        let answer = read("driveway history");
        assert!(answer.history);
        assert_eq!(names(&answer), ["driveway"]);
        assert_eq!(answer.search, None);
        let rows = camera_rows(&answer);
        assert!(rows[1].relevance > rows[0].relevance);
        assert_eq!(rows[1].id, "history/driveway");
        let rows = camera_rows(&read("driveway"));
        assert!(rows[0].relevance > rows[1].relevance);
        assert_eq!(read("history"), Answer::default());
    }

    #[test]
    fn text_that_is_not_for_perch() {
        for text in [
            "",
            "pe",
            "firefox",
            "personal",
            "person of interest",
            "car insurance",
            "today",
            "yesterday",
            "2 + 2",
            "last",
            "camera",
            "person yester",
            "….,/",
        ] {
            assert_eq!(read(text), Answer::default(), "{text}");
        }
    }

    #[test]
    fn an_object_a_camera_and_a_time() {
        let search = |text: &str| read(text).search.unwrap();
        assert_eq!(
            search("person"),
            Search {
                cameras: vec![],
                label: "person".into(),
                span: None
            }
        );
        assert_eq!(search("People").label, "person");
        assert_eq!(search("cars").label, "car");
        assert_eq!(search("school buses").label, "school_bus");
        assert_eq!(search("latest dog").label, "dog");
        let s = search("car driveway today");
        assert_eq!(
            (s.label.as_str(), s.cameras.as_slice()),
            ("car", &["driveway".to_owned()][..])
        );
        assert_eq!(hours("car driveway today"), (0.0, 24.0));
        assert_eq!(
            search("yesterday at the front door person"),
            search("person front door yesterday")
        );
        assert_eq!(search("person front").cameras, ["front_door", "front_path"]);
        // A camera and a time, without an object.
        let s = search("driveway yesterday");
        assert_eq!((s.label.as_str(), s.cameras.len()), ("", 1));
    }

    #[test]
    fn a_camera_named_after_an_object() {
        let answer = read("dog house");
        assert_eq!(names(&answer), ["cam3"]);
        assert_eq!(answer.search, None);
        // "dog" is both.
        let answer = read("dog");
        assert_eq!(names(&answer), ["cam3"]);
        assert_eq!(answer.search.unwrap().label, "dog");
    }

    #[test]
    fn times() {
        assert_eq!(hours("person yesterday"), (-24.0, 0.0));
        assert_eq!(hours("person yesterday evening"), (-7.0, 0.0));
        assert_eq!(hours("person this morning"), (5.0, 12.0));
        assert_eq!(hours("person last night"), (-6.0, 6.0));
        assert_eq!(hours("person tonight"), (18.0, 30.0));
        assert_eq!(hours("person last hour"), (14.0, 15.0));
        assert_eq!(hours("person past 30 minutes"), (14.5, 15.0));
        assert_eq!(hours("person last 2 days"), (-33.0, 15.0));
        assert_eq!(hours("person 2 days ago"), (-48.0, -24.0));
        // Today is a Tuesday.
        assert_eq!(hours("person tuesday"), (0.0, 24.0));
        assert_eq!(hours("person last tuesday"), (-168.0, -144.0));
        assert_eq!(hours("person on sunday morning"), (-43.0, -36.0));
        assert_eq!(hours("person this week"), (-24.0, 24.0));
        assert_eq!(hours("person last week"), (-192.0, -24.0));
        assert_eq!(hours("person 2026-12-20"), (-48.0, -24.0));
        assert_eq!(read("person 2026-13-20"), Answer::default());
    }

    #[test]
    fn days_are_counted_from_1970() {
        assert_eq!(day_number((1970, 1, 1)), 0);
        assert_eq!(day_number((2000, 3, 1)), 11_017);
        assert_eq!(day_number((2024, 2, 29)), 19_782);
        assert_eq!(day_number((2026, 12, 22)), TODAY);
    }

    #[test]
    fn the_request() {
        assert_eq!(
            read("person").search.unwrap().path(),
            "/api/events?labels=person&limit=5&include_thumbnails=0"
        );
        assert_eq!(
            read("car front yesterday").search.unwrap().path(),
            format!(
                "/api/events?cameras=front_door%2Cfront_path&labels=car&after={}&before={}\
                 &limit=5&include_thumbnails=0",
                (TODAY - 1) * 86_400,
                TODAY * 86_400
            )
        );
    }

    #[test]
    fn events_as_rows() {
        let events = json!([
            {"id": "1.5-abc", "label": "person", "sub_label": "Alex", "camera": "front_door",
             "start_time": 10.0},
            {"id": "1.6-abc", "label": "car", "sub_label": null, "camera": "gone_cam",
             "start_time": 5.0, "data": {"recognized_license_plate": "ABC123"}},
            {"label": "car"},
        ]);
        let rows = event_rows(&known(), &events, &|t| format!("at {t}"));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "event/1.5-abc");
        assert_eq!(rows[0].text, "Person · Alex · Front Door");
        assert_eq!(rows[0].subtext, "at 10");
        assert_eq!(rows[1].text, "Car · ABC123 · Gone Cam");
        assert!(rows[0].relevance > rows[1].relevance);
        let none = event_rows(&known(), &Value::Null, &|_| String::new());
        assert_eq!(none.len(), 0);
    }

    #[test]
    fn what_a_line_does() {
        assert_eq!(chosen("camera/front_door"), Some(("camera", "front_door")));
        assert_eq!(chosen("history/cam3"), Some(("history", "cam3")));
        assert_eq!(chosen("event/1.5-abc"), Some(("event", "1.5-abc")));
        for id in [
            "",
            "camera",
            "camera/",
            "open/x",
            "event/../../x",
            "event/a b",
        ] {
            assert_eq!(chosen(id), None, "{id}");
        }
    }
}
