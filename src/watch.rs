//! Is Frigate still watching? Decides, from what Perch sees of the server
//! and of each camera, what is wrong, since when, and when to say so: once
//! for each fault, after it has lasted, and once when it is over. Several
//! cameras failing together make one notification.
//!
//! The evidence comes from `health_object`: the answers to the stats Perch
//! reads anyway, the event socket, and (for the last three faults) what
//! `view` makes of the cameras' pictures. No evidence is not a fault:
//! while the server is away nothing is known of the cameras.

use crate::health::{camera_state, number, Cameras};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// No look at anything for this long (seconds): the computer slept.
const ASLEEP: f64 = 120.0;
/// Frigate starts its cameras one by one: what they do in its first
/// moments (seconds) says nothing.
const STARTING: f64 = 120.0;
/// Stats come every 15 seconds; unchanged for this long, Frigate has
/// stopped making them.
const STUCK: f64 = 90.0;
/// Cameras about to be reported this soon (seconds) are reported with the
/// first: one switch failing takes them all, but not in the same second.
const TOGETHER: f64 = 45.0;
/// Well again for this long (seconds) before saying so.
const WELL: f64 = 60.0;

/// What can be wrong with the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Server {
    /// No answer.
    Unreachable,
    /// Something answers for it (a proxy), with this HTTP status.
    Failing(u16),
    /// It wants a login Perch does not have.
    SignIn,
    /// It answers, but the event socket does not open.
    NoEvents,
    /// It answers, but always with the same old stats.
    Stuck,
}

impl Server {
    /// Perch can't see how the cameras are either.
    fn blinds(self) -> bool {
        self != Server::NoEvents
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// This computer has no network. Shown, never notified.
    Computer,
    Server,
    NoFrames,
    /// Frames arrive, but Frigate skips nearly all of them.
    Skipping,
    Frozen,
    Dark,
    Covered,
    Moved,
}

impl Kind {
    /// Times it must be seen, whatever the time between. Pictures are
    /// minutes apart, and one odd one proves nothing.
    fn times(self) -> u32 {
        match self {
            Kind::Dark | Kind::Moved => 2,
            _ => 3,
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Kind::Computer | Kind::Server | Kind::NoFrames => "network-disconnect",
            Kind::Skipping => "cpu",
            Kind::Frozen => "media-playback-pause",
            Kind::Dark | Kind::Covered => "view-hidden",
            Kind::Moved => "transform-move",
        }
    }
}

/// Which checks are on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checks {
    pub server: bool,
    pub frames: bool,
    pub covered: bool,
    pub moved: bool,
    /// Cameras not to watch.
    pub ignored: Vec<String>,
    /// How long a fault must last (seconds).
    pub lasting: f64,
}

impl Checks {
    fn wants(&self, kind: Kind) -> bool {
        match kind {
            Kind::Computer | Kind::Server => self.server,
            Kind::NoFrames | Kind::Skipping | Kind::Frozen => self.frames,
            Kind::Dark | Kind::Covered => self.covered,
            Kind::Moved => self.moved,
        }
    }
}

#[derive(Clone, Debug)]
struct Fault {
    since: f64,
    times: u32,
    server: Option<Server>,
    /// Not there since, and how often it was not.
    well: Option<(f64, u32)>,
    told: bool,
}

/// Something to tell the user: a fault, or that one is over.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub server: bool,
    pub title: String,
    pub text: String,
    pub icon: &'static str,
    /// The camera whose view changed, to accept its new one.
    pub moved: String,
}

/// Faults by camera ("" for the server) and kind.
#[derive(Default)]
pub struct Watch {
    faults: BTreeMap<(String, Kind), Fault>,
    checks: Checks,
    last_look: Option<f64>,
    /// When the stats last changed, and to what time.
    stats_changed: Option<(f64, f64)>,
}

impl Watch {
    /// The checks that are on now: what the others found is forgotten.
    pub fn set_checks(&mut self, checks: Checks) {
        self.checks = checks;
        let checks = &self.checks;
        self.faults
            .retain(|(c, k), _| checks.wants(*k) && !checks.ignored.contains(c));
    }

    /// Another server: start again.
    pub fn reset(&mut self) {
        *self = Watch {
            checks: self.checks.clone(),
            ..Watch::default()
        };
    }

    /// Something about this computer changed (it slept, or its network did):
    /// what has not been told starts counting again.
    pub fn settle(&mut self) {
        self.faults.retain(|_, f| f.told);
        self.stats_changed = None;
    }

    /// Called with every look at the server, before what it showed.
    pub fn look(&mut self, now: f64) {
        if self
            .last_look
            .is_some_and(|t| !(0.0..ASLEEP).contains(&(now - t)))
        {
            self.settle();
        }
        self.last_look = Some(now);
    }

    /// Evidence for or against a fault.
    fn note(&mut self, now: f64, camera: &str, kind: Kind, there: bool) {
        if !self.checks.wants(kind) || self.checks.ignored.iter().any(|c| c == camera) {
            return;
        }
        let key = (camera.to_owned(), kind);
        if there {
            let f = self.faults.entry(key).or_insert(Fault {
                since: now,
                times: 0,
                server: None,
                well: None,
                told: false,
            });
            f.times = f.times.saturating_add(1);
            f.well = None;
        } else if let Some(f) = self.faults.get_mut(&key) {
            if f.told {
                let (since, times) = f.well.unwrap_or((now, 0));
                f.well = Some((since, times + 1));
            } else {
                self.faults.remove(&key);
            }
        }
    }

    /// How the server answered: None for well. `offline`: this computer has
    /// no network, so nothing can be said of the server.
    pub fn server(&mut self, now: f64, wrong: Option<Server>, offline: bool) {
        self.note(now, "", Kind::Computer, offline);
        // This is of the moment: nothing to wait for or to tell.
        if !offline {
            self.faults.remove(&(String::new(), Kind::Computer));
            self.note(now, "", Kind::Server, wrong.is_some());
            if let Some(f) = self.faults.get_mut(&(String::new(), Kind::Server)) {
                f.server = wrong.or(f.server);
            }
        }
        if offline || wrong.is_some_and(Server::blinds) {
            // Nothing is known of the cameras now, nor, offline, of the
            // server: only what was told is kept.
            self.faults
                .retain(|(c, k), f| f.told || (c.is_empty() && (*k == Kind::Computer || !offline)));
        }
    }

    /// Whether Frigate has stopped making stats: `taken` is when it made
    /// the ones it just gave.
    pub fn stuck(&mut self, now: f64, taken: Option<f64>) -> bool {
        let Some(taken) = taken else { return false };
        match self.stats_changed {
            #[allow(clippy::float_cmp)] // The same number again, or not.
            Some((at, t)) if t == taken => now - at > STUCK,
            _ => {
                self.stats_changed = Some((now, taken));
                false
            }
        }
    }

    /// Frigate has only just started.
    pub fn starting(stats: &Value) -> bool {
        number(&stats["service"]["uptime"]).is_some_and(|u| u < STARTING)
    }

    /// New stats: each camera's frames.
    pub fn stats(&mut self, now: f64, stats: &Value, cameras: &Cameras) {
        let Some(all) = stats["cameras"].as_object() else {
            return;
        };
        // Turned off, or no longer in Frigate: no fault, and no recovery.
        self.faults
            .retain(|(c, _), _| c.is_empty() || (all.contains_key(c) && !cameras.is_off(c)));
        if Watch::starting(stats) {
            return;
        }
        for (id, c) in all {
            match camera_state(cameras, id, c) {
                "off" => {}
                "offline" => {
                    // Whatever was wrong with its picture, this is why now.
                    self.note(now, id, Kind::NoFrames, true);
                    self.faults
                        .retain(|(f, k), _| f != id || *k <= Kind::NoFrames);
                }
                _ => {
                    self.note(now, id, Kind::NoFrames, false);
                    let rate = |key: &str| number(&c[key]).unwrap_or(0.0);
                    // process_fps keeps its last value when processing
                    // stops; frames are then skipped for want of room.
                    let skipping = rate("skipped_fps") >= rate("camera_fps") * 0.9;
                    self.note(now, id, Kind::Skipping, skipping);
                }
            }
        }
    }

    /// The cameras whose pictures are worth looking at: sending frames.
    pub fn sending(stats: &Value, cameras: &Cameras) -> Vec<String> {
        stats["cameras"]
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(id, c)| camera_state(cameras, id, c) == "online")
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// What a camera's picture showed.
    pub fn picture(&mut self, now: f64, camera: &str, seen: crate::view::Seen) {
        // Not sending since: the picture was of before.
        if self
            .faults
            .contains_key(&(camera.to_owned(), Kind::NoFrames))
        {
            return;
        }
        for (kind, there) in [
            (Kind::Frozen, seen.frozen),
            (Kind::Dark, seen.dark),
            (Kind::Covered, seen.covered),
            (Kind::Moved, seen.moved),
        ] {
            if let Some(there) = there {
                self.note(now, camera, kind, there);
            }
        }
        if seen.accepted {
            self.accept(camera);
        }
    }

    /// The view `camera` has now is right: nothing to report, or to be over.
    pub fn accept(&mut self, camera: &str) {
        self.faults.remove(&(camera.to_owned(), Kind::Moved));
    }

    fn lasted(&self, now: f64, kind: Kind, f: &Fault, early: f64) -> bool {
        f.well.is_none() && f.times >= kind.times() && now - f.since >= self.checks.lasting - early
    }

    /// What to say now. While `paused`, nothing, and it waits.
    pub fn notices(&mut self, now: f64, paused: bool, cameras: &Cameras) -> Vec<Notice> {
        if paused {
            return Vec::new();
        }
        let mut out = Vec::new();
        let well = |f: &Fault| {
            f.well
                .is_some_and(|(t, times)| times >= 2 && now - t >= WELL.min(self.checks.lasting))
        };
        let over: BTreeSet<_> = self
            .faults
            .iter()
            .filter(|(_, f)| well(f))
            .map(|(k, _)| k.clone())
            .collect();
        if over.contains(&(String::new(), Kind::Server)) {
            self.faults.remove(&(String::new(), Kind::Server));
            out.push(Notice {
                server: true,
                title: "Connected to Frigate again".into(),
                text: String::new(),
                icon: "network-connect",
                moved: String::new(),
            });
        }
        if over.iter().any(|(c, _)| !c.is_empty()) {
            // With those nearly sure to be well too.
            let mut back = BTreeMap::new();
            self.faults.retain(|(c, k), f| {
                let done = !c.is_empty() && f.well.is_some();
                if done {
                    back.insert(c.clone(), *k);
                }
                !done
            });
            // Still something else wrong with it: not over.
            back.retain(|c, _| !self.faults.iter().any(|((f, _), v)| f == c && v.told));
            out.extend(recovered(&back, cameras));
        }

        let due = |w: &Watch, server: bool, early: f64| -> Vec<(String, Kind)> {
            w.faults
                .iter()
                .filter(|((c, k), f)| {
                    *k != Kind::Computer
                        && c.is_empty() == server
                        && !f.told
                        && w.lasted(now, *k, f, early)
                })
                .map(|(k, _)| k.clone())
                .collect()
        };
        for server in [true, false] {
            if due(self, server, 0.0).is_empty() {
                continue;
            }
            let mut telling = Vec::new();
            for key in due(self, server, TOGETHER) {
                if let Some(f) = self.faults.get_mut(&key) {
                    f.told = true;
                    telling.push((key, f.clone()));
                }
            }
            out.push(broken(&telling, cameras));
        }
        out
    }

    /// What is wrong now, told or not, for the user to see: the server
    /// first, and alone when it is away.
    pub fn problems(&self, now: f64, cameras: &Cameras) -> Vec<Value> {
        let away = self.faults.iter().any(|((c, k), f)| {
            c.is_empty() && self.shown(now, *k, f) && f.server.is_none_or(Server::blinds)
        });
        self.faults
            .iter()
            .filter(|((c, k), f)| (c.is_empty() || !away) && self.shown(now, *k, f))
            .map(|((c, k), f)| {
                let (title, text) = words(&cameras.name(c), *k, f.server);
                json!({
                    "camera": c, "title": title, "text": text, "icon": k.icon(),
                    "since": f.since, "moved": *k == Kind::Moved,
                })
            })
            .collect()
    }

    fn shown(&self, now: f64, kind: Kind, f: &Fault) -> bool {
        f.well.is_none() && (kind == Kind::Computer || f.told || self.lasted(now, kind, f, 0.0))
    }
}

/// One line for a tooltip: the problem, or how many.
pub fn summary(problems: &[Value]) -> String {
    match problems {
        [] => String::new(),
        [one] => one["title"].as_str().unwrap_or_default().to_owned(),
        many => format!("{} problems with cameras", many.len()),
    }
}

/// A fault in words: what, and why or what it means. In English for now,
/// as Perch's other messages from Rust.
fn words(camera: &str, kind: Kind, server: Option<Server>) -> (String, String) {
    let (title, text) = match kind {
        Kind::Computer => (
            "This computer is offline".to_owned(),
            "Perch hears nothing from Frigate until the network is back.".to_owned(),
        ),
        Kind::Server => match server.unwrap_or(Server::Unreachable) {
            Server::Unreachable => (
                "Frigate cannot be reached".to_owned(),
                "The server does not answer. It may be off, or the network to it is down."
                    .to_owned(),
            ),
            Server::Failing(status) => (
                "Frigate is not working".to_owned(),
                if (502..=504).contains(&status) {
                    format!("Its proxy answers, but Frigate itself does not (HTTP {status}).")
                } else {
                    format!("The server answers with an error (HTTP {status}).")
                },
            ),
            Server::SignIn => (
                "Signed out of Frigate".to_owned(),
                "The login has expired or was refused. Open Perch to sign in again.".to_owned(),
            ),
            Server::NoEvents => (
                "No live updates from Frigate".to_owned(),
                "The server answers, but does not send alerts as they happen.".to_owned(),
            ),
            Server::Stuck => (
                "Frigate has stopped responding".to_owned(),
                "The server answers, but its camera figures no longer change.".to_owned(),
            ),
        },
        Kind::NoFrames => (
            format!("{camera} is offline"),
            "Frigate gets no frames from it.".to_owned(),
        ),
        Kind::Skipping => (
            format!("{camera} is not being watched"),
            "Frigate skips nearly all of its frames, so it detects nothing.".to_owned(),
        ),
        Kind::Frozen => (
            format!("{camera} is frozen"),
            "It keeps sending the same picture.".to_owned(),
        ),
        Kind::Dark => (
            format!("{camera} is black"),
            "It usually shows something at this hour. The lens may be covered.".to_owned(),
        ),
        Kind::Covered => (
            format!("{camera} may be covered"),
            "Almost nothing can be made out in its picture.".to_owned(),
        ),
        Kind::Moved => (
            format!("{camera} may have moved"),
            "It no longer shows its usual view.".to_owned(),
        ),
    };
    (title, text)
}

/// Names in a line: "Drive, Yard and 3 more".
fn names<'a>(cameras: &Cameras, ids: impl ExactSizeIterator<Item = &'a String>) -> String {
    let total = ids.len();
    let shown: Vec<String> = ids.take(4).map(|c| cameras.name(c)).collect();
    if total > shown.len() {
        format!("{} and {} more", shown.join(", "), total - shown.len())
    } else {
        shown.join(", ")
    }
}

fn broken(faults: &[((String, Kind), Fault)], cameras: &Cameras) -> Notice {
    let ids: BTreeSet<&String> = faults.iter().map(|((c, _), _)| c).collect();
    let kinds: BTreeSet<Kind> = faults.iter().map(|((_, k), _)| *k).collect();
    let first = faults.first();
    let kind = first.map_or(Kind::Server, |((_, k), _)| *k);
    let (title, text) = if let (true, Some(((camera, _), f))) = (ids.len() == 1, first) {
        words(&cameras.name(camera), kind, f.server)
    } else {
        let what = match kind {
            _ if kinds.len() > 1 => "need attention",
            Kind::NoFrames => "are offline",
            Kind::Skipping => "are not being watched",
            Kind::Frozen => "are frozen",
            Kind::Dark => "are black",
            Kind::Covered => "may be covered",
            _ => "may have moved",
        };
        (
            format!("{} cameras {what}", ids.len()),
            names(cameras, ids.iter().copied()),
        )
    };
    Notice {
        server: kind == Kind::Server,
        title,
        text,
        icon: kind.icon(),
        moved: match first {
            Some(((c, Kind::Moved), _)) if ids.len() == 1 => c.clone(),
            _ => String::new(),
        },
    }
}

fn recovered(back: &BTreeMap<String, Kind>, cameras: &Cameras) -> Option<Notice> {
    let (first, kind) = back.first_key_value()?;
    let (title, text) = if back.len() == 1 {
        let name = cameras.name(first);
        let title = match kind {
            Kind::NoFrames => format!("{name} is back online"),
            Kind::Moved => format!("{name} is back in place"),
            _ => format!("{name} is working again"),
        };
        (title, String::new())
    } else {
        (
            format!("{} cameras are working again", back.len()),
            names(cameras, back.keys()),
        )
    };
    Some(Notice {
        server: false,
        title,
        text,
        icon: "network-connect",
        moved: String::new(),
    })
}

/// What the answer to a request for stats says of the server. `status` is 0
/// for no answer; `online`, whether the event socket is open.
pub fn judge(status: i32, online: bool, stuck: bool) -> Option<Server> {
    match status {
        0 => Some(Server::Unreachable),
        // Some accounts may not read stats: with events coming, all is well.
        403 if online => None,
        401 | 403 => Some(Server::SignIn),
        200..=299 if stuck => Some(Server::Stuck),
        200..=299 if online => None,
        200..=299 => Some(Server::NoEvents),
        s => Some(Server::Failing(u16::try_from(s).unwrap_or(500))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::Seen;

    fn cameras() -> Cameras {
        Cameras::new(
            &json!({"cameras": {"drive": {}, "yard": {}, "gate": {}, "shed": {"enabled": false}}}),
            &json!({}),
        )
    }

    fn checks() -> Checks {
        Checks {
            server: true,
            frames: true,
            covered: true,
            moved: true,
            ignored: Vec::new(),
            lasting: 120.0,
        }
    }

    /// Perch, with a look every 15 seconds.
    struct Perch {
        w: Watch,
        now: f64,
        uptime: f64,
        paused: bool,
        said: Vec<String>,
    }
    impl Perch {
        fn new() -> Perch {
            let mut w = Watch::default();
            w.set_checks(checks());
            Perch {
                w,
                now: 1e6,
                uptime: 1e5,
                paused: false,
                said: Vec::new(),
            }
        }
        fn tell(&mut self) {
            for n in self.w.notices(self.now, self.paused, &cameras()) {
                self.said.push(n.title);
            }
        }
        /// `seconds` with these cameras offline.
        fn up(&mut self, seconds: u32, offline: &[&str]) {
            for _ in 0..seconds / 15 {
                self.now += 15.0;
                self.uptime += 15.0;
                let fps =
                    |c: &str| json!({"camera_fps": if offline.contains(&c) { 0.0 } else { 5.0 }});
                let stats = json!({
                    "cameras": {"drive": fps("drive"), "yard": fps("yard"), "gate": fps("gate"),
                                "shed": {"camera_fps": 0.0}},
                    "service": {"uptime": self.uptime},
                });
                self.w.look(self.now);
                self.w.server(self.now, None, false);
                self.w.stats(self.now, &stats, &cameras());
                self.tell();
            }
        }
        fn down(&mut self, seconds: u32, wrong: Server, offline: bool) {
            for _ in 0..seconds / 15 {
                self.now += 15.0;
                self.w.look(self.now);
                self.w.server(self.now, Some(wrong), offline);
                self.tell();
            }
        }
        fn says_nothing(&mut self) {
            assert_eq!(self.said(), Vec::<String>::new());
        }

        fn said(&mut self) -> Vec<String> {
            std::mem::take(&mut self.said)
        }
        fn shown(&self) -> Vec<String> {
            self.w
                .problems(self.now, &cameras())
                .iter()
                .map(|p| p["title"].as_str().unwrap().to_owned())
                .collect()
        }
    }

    #[test]
    fn a_camera_offline_is_told_once_and_once_when_back() {
        let mut p = Perch::new();
        p.up(60, &[]);
        p.up(120, &["yard"]);
        assert!(p.said().is_empty() && p.shown().is_empty());
        p.up(15, &["yard"]);
        assert_eq!(p.said(), ["Yard is offline"]);
        p.up(3600, &["yard"]);
        p.says_nothing();
        assert_eq!(p.shown(), ["Yard is offline"]);
        p.up(45, &[]);
        assert!(p.said().is_empty() && p.shown().is_empty());
        p.up(600, &[]);
        assert_eq!(p.said(), ["Yard is back online"]);
    }

    #[test]
    fn a_camera_that_comes_and_goes_is_one_fault() {
        let mut p = Perch::new();
        // Short of the wait each time: nothing.
        for _ in 0..10 {
            p.up(90, &["yard"]);
            p.up(30, &[]);
        }
        p.says_nothing();
        // Once told, not again until it has stayed well.
        p.up(150, &["yard"]);
        for _ in 0..10 {
            p.up(30, &[]);
            p.up(150, &["yard"]);
        }
        assert_eq!(p.said(), ["Yard is offline"]);
    }

    #[test]
    fn cameras_failing_together_make_one_notification() {
        let mut p = Perch::new();
        p.up(30, &["yard"]);
        p.up(300, &["yard", "drive", "gate"]);
        assert_eq!(p.said(), ["3 cameras are offline"]);
        assert_eq!(p.shown().len(), 3);
        p.up(30, &["yard"]);
        p.up(300, &[]);
        assert_eq!(p.said(), ["3 cameras are working again"]);
    }

    #[test]
    fn a_server_restart_is_not_a_fault() {
        let mut p = Perch::new();
        p.up(60, &[]);
        p.down(90, Server::Unreachable, false);
        p.uptime = 5.0;
        // Its cameras take a while.
        p.up(105, &["yard", "drive", "gate"]);
        p.up(600, &[]);
        p.says_nothing();
    }

    #[test]
    fn a_server_gone_is_told_once_and_not_its_cameras() {
        let mut p = Perch::new();
        p.up(300, &["yard"]);
        assert_eq!(p.said(), ["Yard is offline"]);
        p.up(60, &["yard", "drive"]);
        p.down(3600, Server::Unreachable, false);
        p.down(600, Server::Failing(502), false);
        assert_eq!(p.said(), ["Frigate cannot be reached"]);
        assert_eq!(p.shown(), ["Frigate is not working"]);
        p.uptime = 5.0;
        p.up(600, &["yard"]);
        // The yard was told of before, and is still offline.
        assert_eq!(p.said(), ["Connected to Frigate again"]);
        assert_eq!(p.shown(), ["Yard is offline"]);
    }

    #[test]
    fn this_computer_offline_is_shown_and_never_told() {
        let mut p = Perch::new();
        p.up(60, &[]);
        p.down(3600, Server::Unreachable, true);
        assert_eq!(p.shown(), ["This computer is offline"]);
        p.down(60, Server::Unreachable, false);
        p.up(600, &[]);
        assert!(p.said().is_empty() && p.shown().is_empty());
    }

    #[test]
    fn sleep_starts_the_count_again() {
        let mut p = Perch::new();
        p.up(60, &[]);
        p.down(30, Server::Unreachable, false);
        p.now += 8.0 * 3600.0;
        // Waking, the network takes a moment.
        p.down(60, Server::Unreachable, false);
        p.up(60, &[]);
        p.says_nothing();
        // The same for a camera that failed before a sleep.
        p.up(60, &["yard"]);
        p.now += 3600.0;
        p.up(60, &["yard"]);
        p.up(60, &[]);
        p.says_nothing();
        // What was told stays told.
        p.up(300, &["yard"]);
        p.now += 3600.0;
        p.up(300, &["yard"]);
        assert_eq!(p.said(), ["Yard is offline"]);
    }

    #[test]
    fn a_pause_holds_what_there_is_to_say() {
        let mut p = Perch::new();
        p.paused = true;
        p.up(600, &["yard"]);
        p.says_nothing();
        assert_eq!(p.shown(), ["Yard is offline"]);
        p.paused = false;
        p.up(15, &["yard"]);
        assert_eq!(p.said(), ["Yard is offline"]);
        // Over and done with during a pause: only the end is news.
        p.paused = true;
        p.up(600, &[]);
        p.up(600, &["drive"]);
        p.up(600, &[]);
        p.paused = false;
        p.up(15, &[]);
        assert_eq!(p.said(), ["Yard is back online"]);
    }

    #[test]
    fn cameras_turned_off_or_not_watched_are_left_out() {
        let mut p = Perch::new();
        p.w.set_checks(Checks {
            ignored: vec!["yard".into()],
            ..checks()
        });
        p.up(600, &["yard"]);
        p.says_nothing();
        p.up(600, &["drive"]);
        assert_eq!(p.said(), ["Drive is offline"]);
        // Turned off in Frigate since: over, without a word.
        let off = Cameras::new(
            &json!({}),
            &json!({"drive": {"config": {"enabled": false}}}),
        );
        p.w.stats(
            p.now,
            &json!({"cameras": {"drive": {"camera_fps": 0}}}),
            &off,
        );
        assert_eq!(p.shown(), Vec::<String>::new());
        p.up(600, &[]);
        p.says_nothing();
        // The check turned off.
        p.up(600, &["gate"]);
        p.w.set_checks(Checks {
            frames: false,
            ..checks()
        });
        assert_eq!(p.shown(), Vec::<String>::new());
    }

    #[test]
    fn skipping_every_frame_is_a_fault() {
        let mut w = Watch::default();
        w.set_checks(checks());
        let mut look = |now: f64, skipped: f64| {
            let stats = json!({"cameras": {"drive": {"camera_fps": 5.0, "process_fps": 5.0,
                "skipped_fps": skipped}}});
            w.look(now);
            w.stats(now, &stats, &cameras());
            w.notices(now, false, &cameras())
        };
        for t in 0..20 {
            assert_eq!(look(f64::from(t) * 15.0, 2.0).len(), 0);
        }
        let said: Vec<Notice> = (20..40)
            .flat_map(|t| look(f64::from(t) * 15.0, 5.0))
            .collect();
        assert_eq!(said.len(), 1);
        assert_eq!(said[0].title, "Drive is not being watched");
    }

    #[test]
    fn pictures_need_to_agree() {
        let mut p = Perch::new();
        let moved = |v: bool| Seen {
            moved: Some(v),
            ..Seen::default()
        };
        let look = |p: &mut Perch, seen: Seen| {
            p.up(180, &[]);
            p.w.picture(p.now, "drive", seen);
            p.tell();
        };
        // One odd picture.
        look(&mut p, moved(true));
        look(&mut p, moved(false));
        p.says_nothing();
        look(&mut p, moved(true));
        look(&mut p, moved(true));
        assert_eq!(p.said(), ["Drive may have moved"]);
        look(&mut p, Seen::default()); // can't say
        assert_eq!(p.shown(), ["Drive may have moved"]);
        // The user, or a day, makes it the usual view.
        look(
            &mut p,
            Seen {
                accepted: true,
                ..moved(false)
            },
        );
        look(&mut p, moved(false));
        assert!(p.said().is_empty() && p.shown().is_empty());
        // Offline is the whole story while it lasts.
        for _ in 0..3 {
            look(
                &mut p,
                Seen {
                    dark: Some(true),
                    ..Seen::default()
                },
            );
        }
        assert_eq!(p.said(), ["Drive is black"]);
        p.up(300, &["drive"]);
        assert_eq!(p.said(), ["Drive is offline"]);
        assert_eq!(p.shown(), ["Drive is offline"]);
    }

    #[test]
    fn what_an_answer_says() {
        assert_eq!(judge(200, true, false), None);
        assert_eq!(judge(200, false, false), Some(Server::NoEvents));
        assert_eq!(judge(200, true, true), Some(Server::Stuck));
        assert_eq!(judge(0, false, false), Some(Server::Unreachable));
        assert_eq!(judge(401, true, false), Some(Server::SignIn));
        assert_eq!(judge(403, true, false), None);
        assert_eq!(judge(502, false, false), Some(Server::Failing(502)));
        let mut w = Watch::default();
        assert!(!w.stuck(0.0, Some(5.0)));
        assert!(!w.stuck(60.0, Some(5.0)));
        assert!(w.stuck(100.0, Some(5.0)));
        assert!(!w.stuck(115.0, Some(20.0)));
        assert!(!w.stuck(1000.0, None));
    }
}
