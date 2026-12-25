use crate::frigate;
use serde_json::{json, Value};

pub const MOST_OBJECTS_OFFERED: usize = 5;
const MOST_CAMERAS_OFFERED: usize = 5;
const LEAST_LETTERS_IN_A_QUERY: usize = 3;

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Known {
    pub camera_names_and_titles: Vec<(String, String)>,
    pub tracked_labels: Vec<String>,
    pub qt_time_format: String,
    pub qt_date_format: String,
}

impl Known {
    pub fn title(&self, camera: &str) -> String {
        self.camera_names_and_titles
            .iter()
            .find(|(name, _)| name == camera)
            .map_or_else(|| frigate::title_words(camera), |(_, title)| title.clone())
    }
}

pub struct Calendar<'a> {
    pub now_unix_seconds: f64,
    pub today_since_1970: i64,
    pub local_midnight_unix_seconds: &'a dyn Fn(i64) -> f64,
}

impl Calendar<'_> {
    fn between_hours(&self, (day, hour): (i64, f64), (end_day, end_hour): (i64, f64)) -> Span {
        Span {
            after: (self.local_midnight_unix_seconds)(day) + hour * 3600.0,
            before: (self.local_midnight_unix_seconds)(end_day) + end_hour * 3600.0,
        }
    }

    fn days(&self, first: i64, last: i64) -> Span {
        self.between_hours((first, 0.0), (last + 1, 0.0))
    }

    fn since(&self, seconds: f64) -> Span {
        Span {
            after: self.now_unix_seconds - seconds,
            before: self.now_unix_seconds,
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
    pub cameras: Vec<String>,
    pub label: String,
    pub span: Option<Span>,
}

impl Search {
    pub fn newest_first_path(&self) -> String {
        let secs = |v: Option<f64>| v.map_or(Value::Null, |v| json!(frigate::whole_secs(v)));
        let query = frigate::query(&json!({
            "cameras": self.cameras.join(","),
            "labels": self.label,
            "after": secs(self.span.map(|s| s.after)),
            "before": secs(self.span.map(|s| s.before)),
            "limit": MOST_OBJECTS_OFFERED,
            "include_thumbnails": 0,
        }));
        format!("/api/events{query}")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    pub name: String,
    pub title: String,
    pub whole_name_typed: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub cameras: Vec<Camera>,
    pub asks_for_history: bool,
    pub search: Option<Search>,
}

const WORDS_ASKING_FOR_WHAT_IS_OFFERED: &[&str] = &[
    "open", "show", "watch", "view", "live", "camera", "cameras", "cam",
];
const HISTORY_WORDS: &[&str] = &["history", "recordings", "recording", "footage"];
const WORDS_THAT_CHANGE_NOTHING: &[&str] = &[
    "a", "an", "the", "at", "on", "in", "by", "near", "from", "since", "seen", "camera", "event",
    "events", "latest", "recent", "last", "find", "show",
];
const DAYS_FROM_MONDAY_TO_1970_01_01: i64 = 3;
const WEEKDAYS: &[&str] = &[
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

fn lower_case_words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

pub fn parse(text: &str, known: &Known, calendar: &Calendar) -> Answer {
    let words = lower_case_words(text);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    if letters(&words) < LEAST_LETTERS_IN_A_QUERY {
        return Answer::default();
    }
    let mut cameras = cameras_whose_words_begin_with(&words, known);
    let mut asks_for_history = false;
    if cameras.is_empty() {
        let words_left_for_a_name: Vec<&str> = words
            .iter()
            .copied()
            .filter(|w| !WORDS_ASKING_FOR_WHAT_IS_OFFERED.contains(w) && !HISTORY_WORDS.contains(w))
            .collect();
        if words_left_for_a_name.len() < words.len() {
            cameras = cameras_whose_words_begin_with(&words_left_for_a_name, known);
            asks_for_history =
                !cameras.is_empty() && words.iter().any(|w| HISTORY_WORDS.contains(w));
        }
    }
    let asks_for_a_camera_alone =
        asks_for_history || (words.len() > 1 && cameras.iter().any(|c| c.whole_name_typed));
    let search = if asks_for_a_camera_alone {
        None
    } else {
        search_if_every_word_has_a_meaning(&words, known, calendar)
    };
    cameras.sort_by_key(|c| !c.whole_name_typed);
    cameras.truncate(MOST_CAMERAS_OFFERED);
    Answer {
        cameras,
        asks_for_history,
        search,
    }
}

fn letters(words: &[&str]) -> usize {
    words.iter().map(|w| w.chars().count()).sum()
}

fn cameras_whose_words_begin_with(words: &[&str], known: &Known) -> Vec<Camera> {
    if letters(words) < LEAST_LETTERS_IN_A_QUERY {
        return Vec::new();
    }
    known
        .camera_names_and_titles
        .iter()
        .filter_map(|(name, title)| {
            let (by_title, by_name) = (lower_case_words(title), lower_case_words(name));
            let begins = |w: &&str| {
                by_title
                    .iter()
                    .chain(&by_name)
                    .any(|part| part.starts_with(*w))
            };
            words.iter().all(begins).then(|| Camera {
                name: name.clone(),
                title: title.clone(),
                whole_name_typed: by_title == words || by_name == words,
            })
        })
        .collect()
}

fn search_if_every_word_has_a_meaning(
    words: &[&str],
    known: &Known,
    calendar: &Calendar,
) -> Option<Search> {
    let mut label = None;
    let mut span = None;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < words.len() {
        if span.is_none() {
            if let Some((words_used, found)) = time_at_start(&words[i..], calendar) {
                span = Some(found);
                i += words_used;
                continue;
            }
        }
        if label.is_none() {
            if let Some((words_used, found)) =
                longest_label_at_start(&words[i..], &known.tracked_labels)
            {
                label = Some(found);
                i += words_used;
                continue;
            }
        }
        if !WORDS_THAT_CHANGE_NOTHING.contains(&words[i]) {
            rest.push(words[i]);
        }
        i += 1;
    }
    let cameras: Vec<String> = if rest.is_empty() {
        Vec::new()
    } else {
        let named = cameras_whose_words_begin_with(&rest, known);
        let one_is_named_in_full = named.iter().any(|c| c.whole_name_typed);
        let named: Vec<String> = named
            .into_iter()
            .filter(|c| c.whole_name_typed || !one_is_named_in_full)
            .map(|c| c.name)
            .collect();
        if named.is_empty() {
            return None;
        }
        named
    };
    let names_an_object = label.is_some();
    let names_a_camera_and_a_time = !cameras.is_empty() && span.is_some();
    (names_an_object || names_a_camera_and_a_time).then(|| Search {
        cameras,
        label: label.unwrap_or_default(),
        span,
    })
}

fn longest_label_at_start(words: &[&str], labels: &[String]) -> Option<(usize, String)> {
    labels
        .iter()
        .filter_map(|label| {
            let parts = lower_case_words(label);
            let last = parts.len().checked_sub(1)?;
            let same = words.len() >= parts.len()
                && parts
                    .iter()
                    .zip(words)
                    .enumerate()
                    .all(|(i, (part, word))| part == word || (i == last && is_plural(word, part)));
            same.then(|| (parts.len(), label.clone()))
        })
        .max_by_key(|(words_used, _)| *words_used)
}

fn is_plural(word: &str, one: &str) -> bool {
    (one == "person" && word == "people")
        || word
            .strip_prefix(one)
            .is_some_and(|end| end == "s" || end == "es")
}

fn time_at_start(words: &[&str], calendar: &Calendar) -> Option<(usize, Span)> {
    let today = calendar.today_since_1970;
    let first = *words.first()?;
    let second = words.get(1).copied().unwrap_or("");
    let third = words.get(2).copied().unwrap_or("");
    let days_since_monday = (today + DAYS_FROM_MONDAY_TO_1970_01_01).rem_euclid(7);
    let part_of = |day: i64, part: &str| match part {
        "morning" => Some(calendar.between_hours((day, 5.0), (day, 12.0))),
        "afternoon" => Some(calendar.between_hours((day, 12.0), (day, 18.0))),
        "evening" => Some(calendar.between_hours((day, 17.0), (day + 1, 0.0))),
        "night" => Some(calendar.between_hours((day, 18.0), (day + 1, 6.0))),
        _ => None,
    };
    let day_or_part_of_it = |words_used: usize, day: i64| {
        words
            .get(words_used)
            .and_then(|part| part_of(day, part))
            .map_or_else(
                || (words_used, calendar.days(day, day)),
                |span| (words_used + 1, span),
            )
    };
    let on_weekday = |name: &str| {
        let index = WEEKDAYS.iter().position(|d| *d == name)?;
        let ago = (days_since_monday - i64::try_from(index).ok()?).rem_euclid(7);
        Some(today - ago)
    };
    match first {
        "today" => return Some(day_or_part_of_it(1, today)),
        "yesterday" => return Some(day_or_part_of_it(1, today - 1)),
        "tonight" => return part_of(today, "night").map(|s| (1, s)),
        "this" if second == "week" => {
            return Some((2, calendar.days(today - days_since_monday, today)))
        }
        "this" => return part_of(today, second).map(|s| (2, s)),
        "last" | "past" => {
            if second == "night" {
                return part_of(today - 1, "night").map(|s| (2, s));
            }
            if second == "week" && first == "last" {
                let monday = today - days_since_monday - 7;
                return Some((2, calendar.days(monday, monday + 6)));
            }
            if let Some(d) = on_weekday(second) {
                return Some(day_or_part_of_it(2, if d == today { d - 7 } else { d }));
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
        return Some(day_or_part_of_it(1, d));
    }
    if matches!(second, "day" | "days") && third == "ago" {
        let n = first.parse::<u16>().ok()?;
        return Some(day_or_part_of_it(3, today - i64::from(n)));
    }
    let date_put_back_together = format!("{first}-{second}-{third}");
    let date = crate::period::date(&date_put_back_together)?;
    (first.len() == 4).then(|| day_or_part_of_it(3, days_since_1970(date)))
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

pub fn days_since_1970((year, month, day): (i32, u32, u32)) -> i64 {
    let (y, m) = (i64::from(year), i64::from(month));
    let year_from_march = if m <= 2 { y - 1 } else { y };
    let year_day = (153 * ((m + 9) % 12) + 2) / 5 + i64::from(day) - 1;
    let leap_days = year_from_march.div_euclid(4) - year_from_march.div_euclid(100)
        + year_from_march.div_euclid(400);
    year_from_march * 365 + leap_days + year_day - 719_468
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: String,
    pub text: String,
    pub subtext: String,
    pub icon: &'static str,
    pub relevance: f64,
    pub exactly_what_was_typed: bool,
}

pub fn camera_rows(answer: &Answer) -> Vec<Row> {
    let mut rows = Vec::new();
    for (i, camera) in (0u8..).zip(&answer.cameras) {
        let relevance = if camera.whole_name_typed { 1.0 } else { 0.8 } - f64::from(i) * 0.05;
        let (open, history) = if answer.asks_for_history {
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
            exactly_what_was_typed: camera.whole_name_typed,
        });
        rows.push(Row {
            id: format!("history/{}", camera.name),
            text: format!("{} · History", camera.title),
            subtext: "Recordings on the timeline".to_owned(),
            icon: "view-history",
            relevance: history,
            exactly_what_was_typed: camera.whole_name_typed,
        });
    }
    rows
}

pub fn event_rows(
    known: &Known,
    events_newest_first: &Value,
    word_time: &dyn Fn(f64) -> String,
) -> Vec<Row> {
    (0u8..)
        .zip(
            frigate::items(events_newest_first)
                .iter()
                .take(MOST_OBJECTS_OFFERED),
        )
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
                subtext: word_time(e["start_time"].as_f64()?),
                icon: frigate::theme_icon(label),
                relevance: 0.7 - f64::from(i) * 0.05,
                exactly_what_was_typed: false,
            })
        })
        .collect()
}

pub fn command_and_argument(id: &str) -> Option<(&'static str, &str)> {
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
    const TUESDAY_2026_12_22: i64 = 20_809;

    fn known() -> Known {
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        Known {
            camera_names_and_titles: vec![
                pair("front_door", "Front Door"),
                pair("front_path", "Front Path"),
                pair("driveway", "Driveway"),
                pair("cam3", "Dog House"),
            ],
            tracked_labels: ["person", "car", "dog", "school_bus"]
                .map(str::to_owned)
                .to_vec(),
            ..Known::default()
        }
    }

    fn read(text: &str) -> Answer {
        read_knowing(text, &known())
    }

    fn read_knowing(text: &str, known: &Known) -> Answer {
        let midnight = |day: i64| f64::from(i32::try_from(day).unwrap()) * DAY;
        parse(
            text,
            known,
            &Calendar {
                now_unix_seconds: midnight(TUESDAY_2026_12_22) + 15.0 * 3600.0,
                today_since_1970: TUESDAY_2026_12_22,
                local_midnight_unix_seconds: &midnight,
            },
        )
    }

    fn names(answer: &Answer) -> Vec<&str> {
        answer.cameras.iter().map(|c| c.name.as_str()).collect()
    }

    fn hours_from_midnight(text: &str) -> (f64, f64) {
        let span = read(text).search.unwrap().span.unwrap();
        let midnight = f64::from(i32::try_from(TUESDAY_2026_12_22).unwrap()) * DAY;
        (
            (span.after - midnight) / 3600.0,
            (span.before - midnight) / 3600.0,
        )
    }

    #[test]
    fn a_camera_by_its_name_or_part_of_it() {
        assert_eq!(names(&read("driveway")), ["driveway"]);
        assert!(read("Driveway").cameras[0].whole_name_typed);
        assert_eq!(names(&read("dri")), ["driveway"]);
        assert!(!read("dri").cameras[0].whole_name_typed);
        assert_eq!(names(&read("front")), ["front_door", "front_path"]);
        assert_eq!(names(&read("front d")), ["front_door"]);
        assert_eq!(names(&read("front_door")), ["front_door"]);
        assert_eq!(names(&read("open front door")), ["front_door"]);
    }

    #[test]
    fn a_camera_alone_asks_frigate_nothing() {
        for text in ["driveway", "front", "front door", "open front door"] {
            assert_eq!(read(text).search, None, "{text}");
        }
    }

    #[test]
    fn a_cameras_history() {
        let answer = read("driveway history");
        assert!(answer.asks_for_history);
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
        assert_eq!(hours_from_midnight("car driveway today"), (0.0, 24.0));
        assert_eq!(
            search("yesterday at the front door person"),
            search("person front door yesterday")
        );
        assert_eq!(search("person front").cameras, ["front_door", "front_path"]);
    }

    #[test]
    fn a_camera_and_a_time_need_no_object() {
        let search = |text: &str| read(text).search.unwrap();
        let s = search("driveway yesterday");
        assert_eq!((s.label.as_str(), s.cameras.len()), ("", 1));
    }

    #[test]
    fn a_camera_named_after_an_object_is_not_a_search_for_it() {
        let answer = read("dog house");
        assert_eq!(names(&answer), ["cam3"]);
        assert_eq!(answer.search, None);
    }

    #[test]
    fn a_word_can_name_both_a_camera_and_an_object() {
        let answer = read("dog");
        assert_eq!(names(&answer), ["cam3"]);
        assert_eq!(answer.search.unwrap().label, "dog");
    }

    #[test]
    fn a_camera_named_in_full_is_not_also_a_longer_name() {
        let mut known = known();
        known
            .camera_names_and_titles
            .push(("path2".to_owned(), "Front Door Path".to_owned()));
        let search = read_knowing("person front door", &known).search.unwrap();
        assert_eq!(search.cameras, ["front_door"]);
    }

    #[test]
    fn times() {
        assert_eq!(hours_from_midnight("person yesterday"), (-24.0, 0.0));
        assert_eq!(hours_from_midnight("person yesterday evening"), (-7.0, 0.0));
        assert_eq!(hours_from_midnight("person this morning"), (5.0, 12.0));
        assert_eq!(hours_from_midnight("person last night"), (-6.0, 6.0));
        assert_eq!(hours_from_midnight("person tonight"), (18.0, 30.0));
        assert_eq!(hours_from_midnight("person last hour"), (14.0, 15.0));
        assert_eq!(hours_from_midnight("person past 30 minutes"), (14.5, 15.0));
        assert_eq!(hours_from_midnight("person last 2 days"), (-33.0, 15.0));
        assert_eq!(hours_from_midnight("person 2 days ago"), (-48.0, -24.0));
        assert_eq!(hours_from_midnight("person tuesday"), (0.0, 24.0));
        assert_eq!(hours_from_midnight("person last tuesday"), (-168.0, -144.0));
        assert_eq!(
            hours_from_midnight("person on sunday morning"),
            (-43.0, -36.0)
        );
        assert_eq!(hours_from_midnight("person this week"), (-24.0, 24.0));
        assert_eq!(hours_from_midnight("person last week"), (-192.0, -24.0));
        assert_eq!(hours_from_midnight("person 2026-12-20"), (-48.0, -24.0));
        assert_eq!(read("person 2026-13-20"), Answer::default());
    }

    #[test]
    fn days_are_counted_from_1970() {
        assert_eq!(days_since_1970((1970, 1, 1)), 0);
        assert_eq!(days_since_1970((2000, 3, 1)), 11_017);
        assert_eq!(days_since_1970((2024, 2, 29)), 19_782);
        assert_eq!(days_since_1970((2026, 12, 22)), TUESDAY_2026_12_22);
    }

    #[test]
    fn the_request_leaves_out_what_was_not_named() {
        assert_eq!(
            read("person").search.unwrap().newest_first_path(),
            "/api/events?labels=person&limit=5&include_thumbnails=0"
        );
        assert_eq!(
            read("car front yesterday")
                .search
                .unwrap()
                .newest_first_path(),
            format!(
                "/api/events?cameras=front_door%2Cfront_path&labels=car&after={}&before={}\
                 &limit=5&include_thumbnails=0",
                (TUESDAY_2026_12_22 - 1) * 86_400,
                TUESDAY_2026_12_22 * 86_400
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
    fn choosing_a_line_runs_an_app_command() {
        assert_eq!(
            command_and_argument("camera/front_door"),
            Some(("camera", "front_door"))
        );
        assert_eq!(
            command_and_argument("history/cam3"),
            Some(("history", "cam3"))
        );
        assert_eq!(
            command_and_argument("event/1.5-abc"),
            Some(("event", "1.5-abc"))
        );
        for id in ["camera/x", "history/x", "event/x"] {
            let (command, _) = command_and_argument(id).unwrap();
            assert!(crate::instance::COMMANDS.contains(&command));
        }
        for id in [
            "",
            "camera",
            "camera/",
            "open/x",
            "event/../../x",
            "event/a b",
        ] {
            assert_eq!(command_and_argument(id), None, "{id}");
        }
    }
}
