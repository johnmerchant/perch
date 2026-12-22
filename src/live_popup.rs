//! When the live pop-up opens and closes: a small window with a camera's
//! live view, shown while Frigate tracks something of a chosen kind there.
//! There is only ever one window. This decides what is in it, from Frigate's
//! `events` messages and the clock, which is passed in.
//!
//! What a camera sees from the first object to the last leaving is one
//! *visit*. A visit opens the window once: closed by the user, or shown for
//! as long as allowed, it stays closed until that camera has been quiet for
//! a while, although Frigate may give the same person a new id meanwhile.
//! With visits on two cameras the newest is shown, and the older one again
//! if it outlasts it.

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// How long a camera must be quiet after a visit was closed before the next
/// one may open the window.
const QUIET: Duration = Duration::from_secs(30);
/// Frigate reports every object it tracks at least once a minute. One not
/// heard of for longer left while the event socket was down.
const STALE: Duration = Duration::from_secs(150);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    New,
    Update,
    End,
}

/// One of Frigate's `events` messages: a tracked object came, changed or
/// went.
#[derive(Debug, PartialEq)]
pub struct Tracked {
    pub change: Change,
    pub id: String,
    pub camera: String,
    pub label: String,
    /// It has not moved for a while, like a parked car.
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

/// The desktops (`XDG_CURRENT_DESKTOP`) that are known to have
/// wlr-layer-shell, so that the window is on top for sure. `LayerShellQt`
/// doesn't say when the compositor lacks it.
pub fn keeps_on_top(desktops: &str) -> bool {
    const KNOWN: &[&str] = &[
        "kde", "sway", "hyprland", "wlroots", "cosmic", "niri", "river",
    ];
    desktops
        .split(':')
        .any(|d| KNOWN.contains(&d.to_ascii_lowercase().as_str()))
}

/// How long the window stays: after the last object left, and at most.
#[derive(Clone, Copy)]
pub struct Limits {
    pub linger: Duration,
    pub longest: Duration,
}

struct Object {
    still: bool,
    heard: Instant,
}

/// The alert (or detection) Frigate made of a visit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Alert {
    /// The review item's.
    pub id: String,
    pub title: String,
}

struct Visit {
    camera: String,
    /// What came last.
    label: String,
    alert: Alert,
    opened: Instant,
    objects: HashMap<String, Object>,
    /// Every object of the visit, gone or not.
    ids: HashSet<String>,
    /// Closed by the user or shown for long enough: not to open again.
    over: bool,
    /// Since when nothing is there. Once the visit is over, things that
    /// stay put don't count: a parked car must not hold back the next one.
    empty_since: Option<Instant>,
}

impl Visit {
    /// Note whether anything is still there, as of `when`.
    fn check(&mut self, when: Instant) {
        let empty = if self.over {
            self.objects.values().all(|o| o.still)
        } else {
            self.objects.is_empty()
        };
        if empty {
            self.empty_since.get_or_insert(when);
        } else {
            self.empty_since = None;
        }
    }

    fn end(&mut self, now: Instant) {
        self.over = true;
        self.empty_since = None;
        self.check(now);
    }
}

#[derive(Default)]
pub struct Popup {
    /// In the order they began.
    visits: Vec<Visit>,
    /// The camera the user opened the window for: it stays until closed.
    pinned: Option<String>,
}

impl Popup {
    /// The camera in the window and what it saw ("" when the user opened
    /// it), or None for no window.
    pub fn showing(&self) -> Option<(&str, &str)> {
        if let Some(camera) = &self.pinned {
            return Some((camera, ""));
        }
        self.visits
            .iter()
            .rev()
            .find(|v| !v.over)
            .map(|v| (v.camera.as_str(), v.label.as_str()))
    }

    /// The alert of the visit in the window.
    pub fn alert(&self) -> Option<&Alert> {
        let (camera, _) = self.showing()?;
        self.visits
            .iter()
            .find(|v| v.camera == camera && !v.over)
            .map(|v| &v.alert)
            .filter(|a| !a.id.is_empty())
    }

    /// Frigate made an alert of the tracked objects `ids`: true if the
    /// window shows them, and so has the alert.
    pub fn offer(&mut self, alert: Alert, camera: &str, ids: &[&str]) -> bool {
        if self.showing().is_none_or(|(shown, _)| shown != camera) {
            return false;
        }
        let visit = self
            .visits
            .iter_mut()
            .find(|v| v.camera == camera && !v.over && ids.iter().any(|id| v.ids.contains(*id)));
        if let Some(visit) = visit {
            visit.alert = alert;
            return true;
        }
        false
    }

    /// Something changes with time alone, so `tick` must be called.
    pub fn ticking(&self) -> bool {
        self.visits
            .iter()
            .any(|v| !v.over || v.empty_since.is_some())
    }

    /// A tracked object changed; `wanted` if its camera and kind are chosen.
    pub fn tracked(&mut self, t: Tracked, wanted: bool, limits: Limits, now: Instant) {
        self.tick(limits, now);
        let visit = self.visits.iter_mut().find(|v| v.camera == t.camera);
        let object = Object {
            still: t.still,
            heard: now,
        };
        match (t.change, visit) {
            // Only something new opens the window: updates come for as long
            // as an object is there.
            (Change::New, None) if wanted => self.visits.push(Visit {
                camera: t.camera,
                label: t.label,
                alert: Alert::default(),
                opened: now,
                ids: HashSet::from([t.id.clone()]),
                objects: HashMap::from([(t.id, object)]),
                over: false,
                empty_since: None,
            }),
            (Change::New, Some(visit)) if wanted => {
                visit.ids.insert(t.id.clone());
                visit.objects.insert(t.id, object);
                visit.label = t.label;
                visit.check(now);
            }
            (Change::Update, Some(visit)) => {
                if let Some(known) = visit.objects.get_mut(&t.id) {
                    *known = object;
                    visit.check(now);
                }
            }
            (Change::End, Some(visit)) => {
                visit.objects.remove(&t.id);
                visit.check(now);
            }
            _ => {}
        }
    }

    /// Time passed: end what has lasted long enough.
    pub fn tick(&mut self, limits: Limits, now: Instant) {
        let since = |t: Instant| now.saturating_duration_since(t);
        self.visits.retain_mut(|v| {
            let last_heard = v.objects.values().map(|o| o.heard).max();
            v.objects.retain(|_, o| since(o.heard) < STALE);
            v.check(last_heard.unwrap_or(now));
            if !v.over && since(v.opened) >= limits.longest {
                v.end(now);
            }
            let wait = if v.over { QUIET } else { limits.linger };
            v.empty_since.is_none_or(|t| since(t) < wait)
        });
    }

    /// The user closed the window: nothing now in view opens it again.
    pub fn close(&mut self, now: Instant) {
        self.pinned = None;
        for v in &mut self.visits {
            v.end(now);
        }
    }

    /// Open the window for `camera` until it is closed, or close it if it
    /// shows that camera.
    pub fn toggle(&mut self, camera: &str, now: Instant) {
        if self.showing().is_some_and(|(shown, _)| shown == camera) {
            self.close(now);
        } else {
            self.pinned = Some(camera.to_owned());
        }
    }

    /// Forget what the cameras see (turned off, or paused); a window the
    /// user opened stays.
    pub fn forget(&mut self) {
        self.visits.clear();
    }

    /// No camera to show: disconnected.
    pub fn unpin(&mut self) {
        self.pinned = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Limits = Limits {
        linger: Duration::from_secs(5),
        longest: Duration::from_secs(60),
    };

    /// A pop-up with a clock in seconds.
    struct Test {
        popup: Popup,
        start: Instant,
        now: u64,
    }

    impl Test {
        fn new() -> Self {
            Self {
                popup: Popup::default(),
                start: Instant::now(),
                now: 0,
            }
        }
        fn at(&mut self, seconds: u64) -> &mut Self {
            self.now = seconds;
            let now = self.time();
            self.popup.tick(LIMITS, now);
            self
        }
        fn time(&self) -> Instant {
            self.start + Duration::from_secs(self.now)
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
    fn opens_and_closes_a_while_after_it_left() {
        let mut t = Test::new();
        assert!(!t.popup.ticking());
        t.new_at("a", "front");
        assert_eq!(t.popup.showing(), Some(("front", "person")));
        assert_eq!(t.at(20).end("a", "front").shows(), "front");
        assert_eq!(t.at(24).shows(), "front");
        assert_eq!(t.at(25).shows(), "");
        assert!(!t.popup.ticking());
        // The next visit opens it again at once.
        assert_eq!(t.at(27).new_at("b", "front").shows(), "front");
    }

    #[test]
    fn someone_back_before_it_closes_keeps_it_open() {
        let mut t = Test::new();
        t.new_at("a", "front").at(10).end("a", "front");
        t.at(13).new_at("b", "front");
        assert_eq!(t.at(30).shows(), "front");
        // An end for one of two leaves it open.
        t.new_at("c", "front").end("b", "front");
        assert_eq!(t.at(40).shows(), "front");
    }

    #[test]
    fn unwanted_and_unknown_objects_do_nothing() {
        let mut t = Test::new();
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
        // There before Perch started (or before it was turned on).
        assert_eq!(t.send(Change::Update, "x", "front", false).shows(), "");
        assert_eq!(t.end("x", "front").shows(), "");
        assert!(!t.popup.ticking());
    }

    #[test]
    fn closed_stays_closed_for_that_visit() {
        let mut t = Test::new();
        t.new_at("a", "front").at(3);
        let now = t.time();
        t.popup.close(now);
        assert_eq!(t.shows(), "");
        // Still there: nothing to wait for, so no timer either.
        assert!(!t.popup.ticking());
        assert_eq!(t.send(Change::Update, "a", "front", false).shows(), "");
        // The same person, lost and found under another id.
        t.at(20).end("a", "front");
        assert_eq!(t.at(30).new_at("b", "front").shows(), "");
        t.at(40).end("b", "front");
        assert!(t.popup.ticking());
        // Another camera is another matter.
        assert_eq!(t.new_at("c", "back").shows(), "back");
        t.end("c", "back");
        // Quiet for long enough: the next one opens it.
        assert_eq!(t.at(70).new_at("d", "front").shows(), "front");
    }

    #[test]
    fn has_a_longest_time() {
        let mut t = Test::new();
        t.new_at("a", "front");
        assert_eq!(t.at(59).shows(), "front");
        assert_eq!(t.at(60).shows(), "");
        assert_eq!(t.send(Change::Update, "a", "front", false).shows(), "");
    }

    #[test]
    fn a_parked_car_does_not_hold_back_the_next() {
        let mut t = Test::new();
        t.new_at("parked", "drive");
        assert_eq!(t.at(60).shows(), "");
        t.send(Change::Update, "parked", "drive", true);
        assert_eq!(t.at(95).new_at("next", "drive").shows(), "drive");
    }

    #[test]
    fn an_end_that_never_came_is_forgotten() {
        let mut t = Test::new();
        t.new_at("a", "front");
        t.at(60);
        assert!(!t.popup.ticking());
        assert_eq!(t.at(400).new_at("b", "front").shows(), "front");
    }

    #[test]
    fn two_cameras_share_one_window() {
        let mut t = Test::new();
        t.new_at("a", "front").at(4).new_at("b", "back");
        assert_eq!(t.shows(), "back");
        // More on the first does not make it flip to and fro.
        assert_eq!(t.new_at("c", "front").shows(), "back");
        // The newer one is done: back to the first.
        t.at(10).end("b", "back");
        assert_eq!(t.at(15).shows(), "front");
        // Closing means all of it.
        t.new_at("d", "back");
        let now = t.time();
        t.popup.close(now);
        assert_eq!(t.shows(), "");
    }

    #[test]
    fn the_user_opens_and_closes_it() {
        let mut t = Test::new();
        let now = t.time();
        t.popup.toggle("yard", now);
        assert_eq!(t.popup.showing(), Some(("yard", "")));
        // Nothing takes it over, and it has no time limit.
        assert_eq!(t.new_at("a", "front").shows(), "yard");
        assert_eq!(t.at(500).shows(), "yard");
        t.popup.toggle("back", now);
        assert_eq!(t.shows(), "back");
        t.popup.toggle("back", now);
        assert_eq!(t.shows(), "");
        // The key also closes one that opened by itself.
        t.new_at("z", "front");
        assert_eq!(t.shows(), "front");
        t.popup.toggle("front", now);
        assert_eq!(t.shows(), "");
    }

    #[test]
    fn an_alert_is_the_windows_only_if_it_shows_its_object() {
        let mut t = Test::new();
        let alert = |id: &str| Alert {
            id: id.into(),
            title: "Person · Front".into(),
        };
        // No window.
        assert!(!t.popup.offer(alert("r0"), "front", &["a"]));
        t.new_at("a", "front");
        assert_eq!(t.popup.alert(), None);
        assert!(!t.popup.offer(alert("r1"), "yard", &["a"]));
        // Something else there, of a kind that was not chosen.
        assert!(!t.popup.offer(alert("r2"), "front", &["dog"]));
        // Gone already, but still in the window.
        t.send(Change::End, "a", "front", false);
        assert!(t.popup.offer(alert("r3"), "front", &["dog", "a"]));
        assert_eq!(t.popup.alert(), Some(&alert("r3")));
        // Another camera takes the window, with its own alert or none.
        t.new_at("b", "yard");
        assert_eq!(t.popup.alert(), None);
        assert!(!t.popup.offer(alert("r4"), "front", &["a"]));
        assert!(t.popup.offer(alert("r5"), "yard", &["b"]));
        // Closed by the user: the next alert of this visit is not shown.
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
        let mut t = Test::new();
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
