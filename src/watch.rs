use crate::health::{camera_state, number, Cameras};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const SLEPT_IF_NO_LOOK_FOR_SECONDS: f64 = 120.0;
const FRIGATE_STARTS_FOR_SECONDS: f64 = 120.0;
const STATS_COME_EVERY_SECONDS: f64 = 15.0;
const STUCK_AFTER_SECONDS: f64 = 6.0 * STATS_COME_EVERY_SECONDS;
const TELL_TOGETHER_WITHIN_SECONDS: f64 = 45.0;
const WELL_FOR_SECONDS: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Server {
    Unreachable,
    Failing(u16),
    SignIn,
    NoEvents,
    Stuck,
}

impl Server {
    fn hides_the_cameras(self) -> bool {
        self != Server::NoEvents
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Computer,
    Server,
    NoFrames,
    Skipping,
    Frozen,
    Dark,
    Covered,
    Moved,
}

impl Kind {
    fn times_seen_before_telling(self) -> u32 {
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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checks {
    pub server: bool,
    pub frames: bool,
    pub covered: bool,
    pub moved: bool,
    pub ignored: Vec<String>,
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
    well: Option<Well>,
    told: bool,
}

#[derive(Clone, Copy, Debug)]
struct Well {
    since: f64,
    times: u32,
}

const NO_CAMERA: &str = "";

fn of_the_server(kind: Kind) -> (String, Kind) {
    (NO_CAMERA.to_owned(), kind)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub server: bool,
    pub title: String,
    pub text: String,
    pub icon: &'static str,
    pub moved: String,
}

#[derive(Default)]
pub struct Watch {
    faults: BTreeMap<(String, Kind), Fault>,
    checks: Checks,
    last_look: Option<f64>,
    stats_changed: Option<StatsChange>,
}

struct StatsChange {
    noticed_at: f64,
    made_at: f64,
}

impl Watch {
    pub fn set_checks(&mut self, checks: Checks) {
        self.checks = checks;
        let checks = &self.checks;
        self.faults
            .retain(|(c, k), _| checks.wants(*k) && !checks.ignored.contains(c));
    }

    pub fn reset(&mut self) {
        *self = Watch {
            checks: self.checks.clone(),
            ..Watch::default()
        };
    }

    pub fn settle(&mut self) {
        self.faults.retain(|_, f| f.told);
        self.stats_changed = None;
    }

    pub fn look(&mut self, now: f64) {
        if self
            .last_look
            .is_some_and(|t| !(0.0..SLEPT_IF_NO_LOOK_FOR_SECONDS).contains(&(now - t)))
        {
            self.settle();
        }
        self.last_look = Some(now);
    }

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
                let well = f.well.get_or_insert(Well {
                    since: now,
                    times: 0,
                });
                well.times += 1;
            } else {
                self.faults.remove(&key);
            }
        }
    }

    pub fn server(&mut self, now: f64, wrong: Option<Server>, offline: bool) {
        self.note(now, NO_CAMERA, Kind::Computer, offline);
        if !offline {
            self.faults.remove(&of_the_server(Kind::Computer));
            self.note(now, NO_CAMERA, Kind::Server, wrong.is_some());
            if let Some(f) = self.faults.get_mut(&of_the_server(Kind::Server)) {
                f.server = wrong.or(f.server);
            }
        }
        if offline || wrong.is_some_and(Server::hides_the_cameras) {
            self.faults.retain(|(c, k), f| {
                let still_known = c.is_empty() && (*k == Kind::Computer || !offline);
                f.told || still_known
            });
        }
    }

    pub fn stuck(&mut self, now: f64, taken: Option<f64>) -> bool {
        let Some(taken) = taken else { return false };
        match &self.stats_changed {
            #[allow(clippy::float_cmp, reason = "the same number again, or not")]
            Some(last) if last.made_at == taken => now - last.noticed_at > STUCK_AFTER_SECONDS,
            _ => {
                self.stats_changed = Some(StatsChange {
                    noticed_at: now,
                    made_at: taken,
                });
                false
            }
        }
    }

    pub fn starting(stats: &Value) -> bool {
        number(&stats["service"]["uptime"]).is_some_and(|u| u < FRIGATE_STARTS_FOR_SECONDS)
    }

    pub fn stats(&mut self, now: f64, stats: &Value, cameras: &Cameras) {
        const NEARLY_ALL: f64 = 0.9;
        let Some(all) = stats["cameras"].as_object() else {
            return;
        };
        self.faults.retain(|(c, _), _| {
            let still_in_use = all.contains_key(c) && !cameras.is_off(c);
            c.is_empty() || still_in_use
        });
        if Watch::starting(stats) {
            return;
        }
        for (id, c) in all {
            match camera_state(cameras, id, c) {
                "off" => {}
                "offline" => {
                    self.note(now, id, Kind::NoFrames, true);
                    self.faults.retain(|(f, k), _| {
                        let explained_by_no_frames = f == id && *k > Kind::NoFrames;
                        !explained_by_no_frames
                    });
                }
                _ => {
                    self.note(now, id, Kind::NoFrames, false);
                    let rate = |key: &str| number(&c[key]).unwrap_or(0.0);
                    let skipping = rate("skipped_fps") >= rate("camera_fps") * NEARLY_ALL;
                    self.note(now, id, Kind::Skipping, skipping);
                }
            }
        }
    }

    pub fn sending(stats: &Value, cameras: &Cameras) -> Vec<String> {
        stats["cameras"]
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(id, c)| camera_state(cameras, id, c) == "online")
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub fn picture(&mut self, now: f64, camera: &str, seen: crate::view::Seen) {
        let taken_before_it_went_offline = self
            .faults
            .contains_key(&(camera.to_owned(), Kind::NoFrames));
        if taken_before_it_went_offline {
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

    pub fn accept(&mut self, camera: &str) {
        self.faults.remove(&(camera.to_owned(), Kind::Moved));
    }

    fn lasted(&self, now: f64, kind: Kind, f: &Fault, seconds_early: f64) -> bool {
        f.well.is_none()
            && f.times >= kind.times_seen_before_telling()
            && now - f.since >= self.checks.lasting - seconds_early
    }

    pub fn notices(&mut self, now: f64, paused: bool, cameras: &Cameras) -> Vec<Notice> {
        if paused {
            return Vec::new();
        }
        let mut out = Vec::new();
        let well = |f: &Fault| {
            f.well.is_some_and(|w| {
                w.times >= 2 && now - w.since >= WELL_FOR_SECONDS.min(self.checks.lasting)
            })
        };
        let over: BTreeSet<_> = self
            .faults
            .iter()
            .filter(|(_, f)| well(f))
            .map(|(k, _)| k.clone())
            .collect();
        if over.contains(&of_the_server(Kind::Server)) {
            self.faults.remove(&of_the_server(Kind::Server));
            out.push(Notice {
                server: true,
                title: "Connected to Frigate again".into(),
                text: String::new(),
                icon: "network-connect",
                moved: String::new(),
            });
        }
        if over.iter().any(|(c, _)| !c.is_empty()) {
            let mut back = BTreeMap::new();
            self.faults.retain(|(c, k), f| {
                let well_or_nearly_sure_to_be = f.well.is_some();
                let done = !c.is_empty() && well_or_nearly_sure_to_be;
                if done {
                    back.insert(c.clone(), *k);
                }
                !done
            });
            back.retain(|c, _| {
                let something_else_is_wrong =
                    self.faults.iter().any(|((f, _), v)| f == c && v.told);
                !something_else_is_wrong
            });
            out.extend(recovered(&back, cameras));
        }

        let due = |w: &Watch, server: bool, seconds_early: f64| -> Vec<(String, Kind)> {
            w.faults
                .iter()
                .filter(|((c, k), f)| {
                    *k != Kind::Computer
                        && c.is_empty() == server
                        && !f.told
                        && w.lasted(now, *k, f, seconds_early)
                })
                .map(|(k, _)| k.clone())
                .collect()
        };
        for server in [true, false] {
            if due(self, server, 0.0).is_empty() {
                continue;
            }
            let mut telling = Vec::new();
            for key in due(self, server, TELL_TOGETHER_WITHIN_SECONDS) {
                if let Some(f) = self.faults.get_mut(&key) {
                    f.told = true;
                    telling.push((key, f.clone()));
                }
            }
            out.push(broken(&telling, cameras));
        }
        out
    }

    pub fn problems(&self, now: f64, cameras: &Cameras) -> Vec<Value> {
        let away = self.faults.iter().any(|((c, k), f)| {
            c.is_empty() && self.shown(now, *k, f) && f.server.is_none_or(Server::hides_the_cameras)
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

pub fn summary(problems: &[Value]) -> String {
    match problems {
        [] => String::new(),
        [one] => one["title"].as_str().unwrap_or_default().to_owned(),
        many => format!("{} problems with cameras", many.len()),
    }
}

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

fn names<'a>(cameras: &Cameras, ids: impl ExactSizeIterator<Item = &'a String>) -> String {
    const MOST_NAMED: usize = 4;
    let total = ids.len();
    let shown: Vec<String> = ids.take(MOST_NAMED).map(|c| cameras.name(c)).collect();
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

pub fn judge(status: i32, online: bool, stuck: bool) -> Option<Server> {
    const NO_ANSWER: i32 = 0;
    match status {
        NO_ANSWER => Some(Server::Unreachable),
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

    const LOOK_EVERY_SECONDS: u32 = 15;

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
        fn up(&mut self, seconds: u32, offline: &[&str]) {
            for _ in 0..seconds / LOOK_EVERY_SECONDS {
                self.now += f64::from(LOOK_EVERY_SECONDS);
                self.uptime += f64::from(LOOK_EVERY_SECONDS);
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
            for _ in 0..seconds / LOOK_EVERY_SECONDS {
                self.now += f64::from(LOOK_EVERY_SECONDS);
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
    fn a_camera_back_before_the_fault_lasted_says_nothing() {
        let mut p = Perch::new();
        for _ in 0..10 {
            p.up(90, &["yard"]);
            p.up(30, &[]);
        }
        p.says_nothing();
    }

    #[test]
    fn a_camera_that_comes_and_goes_is_told_once_until_it_stays_well() {
        let mut p = Perch::new();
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
        let while_its_cameras_start = 105;
        p.up(while_its_cameras_start, &["yard", "drive", "gate"]);
        p.up(600, &[]);
        p.says_nothing();
    }

    #[test]
    fn a_server_gone_is_told_once_and_a_camera_told_before_not_again() {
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
    fn a_network_slow_to_wake_after_sleep_is_not_a_fault() {
        let mut p = Perch::new();
        p.up(60, &[]);
        p.down(30, Server::Unreachable, false);
        p.now += 8.0 * 3600.0;
        p.down(60, Server::Unreachable, false);
        p.up(60, &[]);
        p.says_nothing();
    }

    #[test]
    fn sleep_starts_the_count_again_for_a_camera() {
        let mut p = Perch::new();
        p.up(60, &["yard"]);
        p.now += 3600.0;
        p.up(60, &["yard"]);
        p.up(60, &[]);
        p.says_nothing();
    }

    #[test]
    fn what_was_told_before_sleep_is_not_told_again() {
        let mut p = Perch::new();
        p.up(300, &["yard"]);
        p.now += 3600.0;
        p.up(300, &["yard"]);
        assert_eq!(p.said(), ["Yard is offline"]);
    }

    #[test]
    fn a_pause_holds_what_there_is_to_say_but_not_what_came_and_went() {
        let mut p = Perch::new();
        p.paused = true;
        p.up(600, &["yard"]);
        p.says_nothing();
        assert_eq!(p.shown(), ["Yard is offline"]);
        p.paused = false;
        p.up(15, &["yard"]);
        assert_eq!(p.said(), ["Yard is offline"]);
        p.paused = true;
        p.up(600, &[]);
        p.up(600, &["drive"]);
        p.up(600, &[]);
        p.paused = false;
        p.up(15, &[]);
        assert_eq!(p.said(), ["Yard is back online"]);
    }

    #[test]
    fn a_camera_ignored_or_turned_off_or_unchecked_is_over_without_a_word() {
        let mut p = Perch::new();
        p.w.set_checks(Checks {
            ignored: vec!["yard".into()],
            ..checks()
        });
        p.up(600, &["yard"]);
        p.says_nothing();
        p.up(600, &["drive"]);
        assert_eq!(p.said(), ["Drive is offline"]);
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
        p.up(600, &["gate"]);
        p.w.set_checks(Checks {
            frames: false,
            ..checks()
        });
        assert_eq!(p.shown(), Vec::<String>::new());
    }

    #[test]
    fn skipping_every_frame_is_a_fault_though_process_fps_stays_up() {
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

    fn moved(v: bool) -> Seen {
        Seen {
            moved: Some(v),
            ..Seen::default()
        }
    }

    fn look(p: &mut Perch, seen: Seen) {
        p.up(180, &[]);
        p.w.picture(p.now, "drive", seen);
        p.tell();
    }

    #[test]
    fn one_odd_picture_proves_nothing() {
        let mut p = Perch::new();
        look(&mut p, moved(true));
        look(&mut p, moved(false));
        p.says_nothing();
        look(&mut p, moved(true));
        look(&mut p, moved(true));
        assert_eq!(p.said(), ["Drive may have moved"]);
        let cannot_say = Seen::default();
        look(&mut p, cannot_say);
        assert_eq!(p.shown(), ["Drive may have moved"]);
    }

    #[test]
    fn a_view_accepted_is_no_fault_and_no_recovery() {
        let mut p = Perch::new();
        look(&mut p, moved(true));
        look(&mut p, moved(true));
        assert_eq!(p.said(), ["Drive may have moved"]);
        look(
            &mut p,
            Seen {
                accepted: true,
                ..moved(false)
            },
        );
        look(&mut p, moved(false));
        assert!(p.said().is_empty() && p.shown().is_empty());
    }

    #[test]
    fn offline_is_the_whole_story_while_it_lasts() {
        let mut p = Perch::new();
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
        assert_eq!(judge(502, false, false), Some(Server::Failing(502)));
    }

    #[test]
    fn an_account_that_may_not_read_stats_is_well_while_events_come() {
        assert_eq!(judge(403, true, false), None);
        assert_eq!(judge(403, false, false), Some(Server::SignIn));
    }

    #[test]
    fn frigate_is_stuck_once_its_stats_stay_the_same() {
        let mut w = Watch::default();
        assert!(!w.stuck(0.0, Some(5.0)));
        assert!(!w.stuck(60.0, Some(5.0)));
        assert!(w.stuck(100.0, Some(5.0)));
        assert!(!w.stuck(115.0, Some(20.0)));
        assert!(!w.stuck(1000.0, None));
    }
}
