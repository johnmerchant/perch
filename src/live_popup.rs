use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const QUIET_BEFORE_OPENING_AGAIN: Duration = Duration::from_secs(30);
const GONE_WHEN_UNHEARD_OF_FOR: Duration = Duration::from_secs(150);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    New,
    Update,
    End,
}

#[derive(Debug, PartialEq)]
pub struct Tracked {
    pub change: Change,
    pub id: String,
    pub camera: String,
    pub label: String,
    pub still: bool,
}

pub fn parse(payload: &str) -> Option<Tracked> {
    let v: Value = serde_json::from_str(payload).ok()?;
    let after = &v["after"];
    let text = |key: &str| after[key].as_str().map(str::to_owned);
    Some(Tracked {
        change: match v["type"].as_str()? {
            "new" => Change::New,
            "update" => Change::Update,
            "end" => Change::End,
            _ => return None,
        },
        id: text("id")?,
        camera: text("camera")?,
        label: text("label")?,
        still: after["stationary"].as_bool().unwrap_or(false),
    })
}

pub fn keeps_on_top(desktops: &str) -> bool {
    const WITH_LAYER_SHELL: &[&str] = &[
        "kde", "sway", "hyprland", "wlroots", "cosmic", "niri", "river",
    ];
    desktops
        .split(':')
        .any(|d| WITH_LAYER_SHELL.contains(&d.to_ascii_lowercase().as_str()))
}

#[derive(Clone, Copy)]
pub struct Limits {
    pub linger: Duration,
    pub longest: Duration,
}

struct Object {
    still: bool,
    heard: Instant,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Alert {
    pub review_id: String,
    pub title: String,
}

struct Visit {
    camera: String,
    latest_label: String,
    alert: Alert,
    opened: Instant,
    objects: HashMap<String, Object>,
    ids_even_if_gone: HashSet<String>,
    over: bool,
    empty_since: Option<Instant>,
}

impl Visit {
    fn note_if_empty(&mut self, when: Instant) {
        let nothing_worth_waiting_for = if self.over {
            self.objects.values().all(|o| o.still)
        } else {
            self.objects.is_empty()
        };
        if nothing_worth_waiting_for {
            self.empty_since.get_or_insert(when);
        } else {
            self.empty_since = None;
        }
    }

    fn end(&mut self, now: Instant) {
        self.over = true;
        self.empty_since = None;
        self.note_if_empty(now);
    }
}

#[derive(Default)]
pub struct Popup {
    visits_oldest_first: Vec<Visit>,
    opened_by_user: Option<String>,
}

impl Popup {
    pub fn showing(&self) -> Option<(&str, &str)> {
        if let Some(camera) = &self.opened_by_user {
            return Some((camera, ""));
        }
        self.visits_oldest_first
            .iter()
            .rev()
            .find(|v| !v.over)
            .map(|v| (v.camera.as_str(), v.latest_label.as_str()))
    }

    pub fn alert(&self) -> Option<&Alert> {
        let (camera, _) = self.showing()?;
        self.visits_oldest_first
            .iter()
            .find(|v| v.camera == camera && !v.over)
            .map(|v| &v.alert)
            .filter(|a| !a.review_id.is_empty())
    }

    pub fn offer(&mut self, alert: Alert, camera: &str, ids: &[&str]) -> bool {
        if self.showing().is_none_or(|(shown, _)| shown != camera) {
            return false;
        }
        let visit = self.visits_oldest_first.iter_mut().find(|v| {
            v.camera == camera && !v.over && ids.iter().any(|id| v.ids_even_if_gone.contains(*id))
        });
        if let Some(visit) = visit {
            visit.alert = alert;
            return true;
        }
        false
    }

    pub fn ticking(&self) -> bool {
        self.visits_oldest_first
            .iter()
            .any(|v| !v.over || v.empty_since.is_some())
    }

    pub fn tracked(&mut self, t: Tracked, wanted: bool, limits: Limits, now: Instant) {
        self.tick(limits, now);
        let visit = self
            .visits_oldest_first
            .iter_mut()
            .find(|v| v.camera == t.camera);
        let object = Object {
            still: t.still,
            heard: now,
        };
        match (t.change, visit) {
            (Change::New, None) if wanted => self.visits_oldest_first.push(Visit {
                camera: t.camera,
                latest_label: t.label,
                alert: Alert::default(),
                opened: now,
                ids_even_if_gone: HashSet::from([t.id.clone()]),
                objects: HashMap::from([(t.id, object)]),
                over: false,
                empty_since: None,
            }),
            (Change::New, Some(visit)) if wanted => {
                visit.ids_even_if_gone.insert(t.id.clone());
                visit.objects.insert(t.id, object);
                visit.latest_label = t.label;
                visit.note_if_empty(now);
            }
            (Change::Update, Some(visit)) => {
                if let Some(known) = visit.objects.get_mut(&t.id) {
                    *known = object;
                    visit.note_if_empty(now);
                }
            }
            (Change::End, Some(visit)) => {
                visit.objects.remove(&t.id);
                visit.note_if_empty(now);
            }
            _ => {}
        }
    }

    pub fn tick(&mut self, limits: Limits, now: Instant) {
        let since = |t: Instant| now.saturating_duration_since(t);
        self.visits_oldest_first.retain_mut(|v| {
            let last_heard = v.objects.values().map(|o| o.heard).max();
            v.objects
                .retain(|_, o| since(o.heard) < GONE_WHEN_UNHEARD_OF_FOR);
            v.note_if_empty(last_heard.unwrap_or(now));
            if !v.over && since(v.opened) >= limits.longest {
                v.end(now);
            }
            let wait = if v.over {
                QUIET_BEFORE_OPENING_AGAIN
            } else {
                limits.linger
            };
            v.empty_since.is_none_or(|t| since(t) < wait)
        });
    }

    pub fn close(&mut self, now: Instant) {
        self.opened_by_user = None;
        for v in &mut self.visits_oldest_first {
            v.end(now);
        }
    }

    pub fn toggle(&mut self, camera: &str, now: Instant) {
        if self.showing().is_some_and(|(shown, _)| shown == camera) {
            self.close(now);
        } else {
            self.opened_by_user = Some(camera.to_owned());
        }
    }

    pub fn forget(&mut self) {
        self.visits_oldest_first.clear();
    }

    pub fn unpin(&mut self) {
        self.opened_by_user = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Limits = Limits {
        linger: Duration::from_secs(5),
        longest: Duration::from_secs(60),
    };

    struct PopupWithClock {
        popup: Popup,
        start: Instant,
        seconds: u64,
    }

    impl PopupWithClock {
        fn new() -> Self {
            Self {
                popup: Popup::default(),
                start: Instant::now(),
                seconds: 0,
            }
        }
        fn at(&mut self, seconds: u64) -> &mut Self {
            self.seconds = seconds;
            let now = self.time();
            self.popup.tick(LIMITS, now);
            self
        }
        fn time(&self) -> Instant {
            self.start + Duration::from_secs(self.seconds)
        }
        fn send(&mut self, change: Change, id: &str, camera: &str, still: bool) -> &mut Self {
            let t = Tracked {
                change,
                id: id.into(),
                camera: camera.into(),
                label: "person".into(),
                still,
            };
            let now = self.time();
            self.popup.tracked(t, true, LIMITS, now);
            self
        }
        fn new_at(&mut self, id: &str, camera: &str) -> &mut Self {
            self.send(Change::New, id, camera, false)
        }
        fn end(&mut self, id: &str, camera: &str) -> &mut Self {
            self.send(Change::End, id, camera, false)
        }
        fn shows(&self) -> &str {
            self.popup.showing().map_or("", |(camera, _)| camera)
        }
    }

    #[test]
    fn reads_frigates_messages() {
        let t = parse(
            r#"{"type":"new","before":{"id":"1.5-ab"},"after":{"id":"1.5-ab","camera":"front",
                "label":"person","stationary":false,"false_positive":false}}"#,
        )
        .unwrap();
        assert_eq!(t.change, Change::New);
        assert_eq!((t.id.as_str(), t.camera.as_str()), ("1.5-ab", "front"));
        assert!(!t.still);
        assert_eq!(parse(r#"{"type":"new","after":{}}"#), None);
        assert_eq!(parse(r#"{"type":"odd","after":{"id":"1"}}"#), None);
        assert_eq!(parse("no"), None);
    }

    #[test]
    fn opens_closes_a_while_after_it_left_and_opens_for_the_next() {
        let mut t = PopupWithClock::new();
        assert!(!t.popup.ticking());
        t.new_at("a", "front");
        assert_eq!(t.popup.showing(), Some(("front", "person")));
        assert_eq!(t.at(20).end("a", "front").shows(), "front");
        assert_eq!(t.at(24).shows(), "front");
        assert_eq!(t.at(25).shows(), "");
        assert!(!t.popup.ticking());
        assert_eq!(t.at(27).new_at("b", "front").shows(), "front");
    }

    #[test]
    fn someone_back_before_it_closes_keeps_it_open() {
        let mut t = PopupWithClock::new();
        t.new_at("a", "front").at(10).end("a", "front");
        t.at(13).new_at("b", "front");
        assert_eq!(t.at(30).shows(), "front");
    }

    #[test]
    fn one_of_two_leaving_keeps_it_open() {
        let mut t = PopupWithClock::new();
        t.new_at("b", "front");
        t.new_at("c", "front").end("b", "front");
        assert_eq!(t.at(40).shows(), "front");
    }

    #[test]
    fn an_object_that_was_not_chosen_opens_nothing() {
        let mut t = PopupWithClock::new();
        let now = t.time();
        let dog = Tracked {
            change: Change::New,
            id: "d".into(),
            camera: "front".into(),
            label: "dog".into(),
            still: false,
        };
        t.popup.tracked(dog, false, LIMITS, now);
        assert_eq!(t.shows(), "");
        assert!(!t.popup.ticking());
    }

    #[test]
    fn an_object_there_before_perch_watched_opens_nothing() {
        let mut t = PopupWithClock::new();
        assert_eq!(t.send(Change::Update, "x", "front", false).shows(), "");
        assert_eq!(t.end("x", "front").shows(), "");
        assert!(!t.popup.ticking());
    }

    #[test]
    fn closed_stays_closed_until_that_camera_was_quiet_even_under_a_new_id() {
        let mut t = PopupWithClock::new();
        t.new_at("a", "front").at(3);
        let now = t.time();
        t.popup.close(now);
        assert_eq!(t.shows(), "");
        assert!(!t.popup.ticking());
        assert_eq!(t.send(Change::Update, "a", "front", false).shows(), "");
        t.at(20).end("a", "front");
        assert_eq!(t.at(30).new_at("b", "front").shows(), "");
        t.at(40).end("b", "front");
        assert!(t.popup.ticking());
        assert_eq!(t.new_at("c", "back").shows(), "back");
        t.end("c", "back");
        assert_eq!(t.at(70).new_at("d", "front").shows(), "front");
    }

    #[test]
    fn has_a_longest_time() {
        let mut t = PopupWithClock::new();
        t.new_at("a", "front");
        assert_eq!(t.at(59).shows(), "front");
        assert_eq!(t.at(60).shows(), "");
        assert_eq!(t.send(Change::Update, "a", "front", false).shows(), "");
    }

    #[test]
    fn a_parked_car_does_not_hold_back_the_next() {
        let mut t = PopupWithClock::new();
        t.new_at("parked", "drive");
        assert_eq!(t.at(60).shows(), "");
        t.send(Change::Update, "parked", "drive", true);
        assert_eq!(t.at(95).new_at("next", "drive").shows(), "drive");
    }

    #[test]
    fn an_object_heard_of_every_minute_is_still_there() {
        let mut t = PopupWithClock::new();
        t.new_at("a", "front");
        for minute in 1..=5 {
            t.at(minute * 60).send(Change::Update, "a", "front", false);
        }
        assert_eq!(t.at(301).new_at("b", "front").shows(), "");
    }

    #[test]
    fn an_end_that_never_came_is_forgotten() {
        let mut t = PopupWithClock::new();
        t.new_at("a", "front");
        t.at(60);
        assert!(!t.popup.ticking());
        assert_eq!(t.at(400).new_at("b", "front").shows(), "front");
    }

    #[test]
    fn the_newest_visit_has_the_window_and_the_older_one_gets_it_back() {
        let mut t = PopupWithClock::new();
        t.new_at("a", "front").at(4).new_at("b", "back");
        assert_eq!(t.shows(), "back");
        assert_eq!(t.new_at("c", "front").shows(), "back");
        t.at(10).end("b", "back");
        assert_eq!(t.at(15).shows(), "front");
    }

    #[test]
    fn closing_is_for_every_camera_in_view() {
        let mut t = PopupWithClock::new();
        t.new_at("a", "front").new_at("d", "back");
        let now = t.time();
        t.popup.close(now);
        assert_eq!(t.shows(), "");
    }

    #[test]
    fn the_users_window_stays_until_the_user_closes_it() {
        let mut t = PopupWithClock::new();
        let now = t.time();
        t.popup.toggle("yard", now);
        assert_eq!(t.popup.showing(), Some(("yard", "")));
        assert_eq!(t.new_at("a", "front").shows(), "yard");
        assert_eq!(t.at(500).shows(), "yard");
        t.popup.toggle("back", now);
        assert_eq!(t.shows(), "back");
        t.popup.toggle("back", now);
        assert_eq!(t.shows(), "");
    }

    #[test]
    fn toggling_also_closes_a_window_that_opened_by_itself() {
        let mut t = PopupWithClock::new();
        let now = t.time();
        t.new_at("z", "front");
        assert_eq!(t.shows(), "front");
        t.popup.toggle("front", now);
        assert_eq!(t.shows(), "");
    }

    #[test]
    fn an_alert_is_the_windows_only_if_it_shows_or_showed_its_object() {
        let mut t = PopupWithClock::new();
        let alert = |id: &str| Alert {
            review_id: id.into(),
            title: "Person · Front".into(),
        };
        assert!(!t.popup.offer(alert("r0"), "front", &["a"]));
        t.new_at("a", "front");
        assert_eq!(t.popup.alert(), None);
        assert!(!t.popup.offer(alert("r1"), "yard", &["a"]));
        assert!(!t.popup.offer(alert("r2"), "front", &["dog"]));
        t.send(Change::End, "a", "front", false);
        assert!(t.popup.offer(alert("r3"), "front", &["dog", "a"]));
        assert_eq!(t.popup.alert(), Some(&alert("r3")));
        t.new_at("b", "yard");
        assert_eq!(t.popup.alert(), None);
        assert!(!t.popup.offer(alert("r4"), "front", &["a"]));
        assert!(t.popup.offer(alert("r5"), "yard", &["b"]));
    }

    #[test]
    fn a_closed_window_takes_no_more_alerts_of_that_visit() {
        let mut t = PopupWithClock::new();
        t.new_at("b", "yard");
        let alert = |id: &str| Alert {
            review_id: id.into(),
            title: "Person · Yard".into(),
        };
        assert!(t.popup.offer(alert("r5"), "yard", &["b"]));
        let now = t.time();
        t.popup.close(now);
        assert_eq!(t.popup.alert(), None);
        assert!(!t.popup.offer(alert("r6"), "yard", &["b"]));
    }

    #[test]
    fn only_known_desktops_keep_it_on_top() {
        assert!(keeps_on_top("KDE"));
        assert!(keeps_on_top("sway:wlroots"));
        assert!(!keeps_on_top("ubuntu:GNOME"));
        assert!(!keeps_on_top(""));
    }

    #[test]
    fn pausing_forgets_visits_but_not_the_users_window() {
        let mut t = PopupWithClock::new();
        t.new_at("a", "front");
        t.popup.forget();
        assert_eq!(t.shows(), "");
        let now = t.time();
        t.popup.toggle("yard", now);
        t.popup.forget();
        assert_eq!(t.shows(), "yard");
        t.popup.unpin();
        assert_eq!(t.shows(), "");
    }
}
