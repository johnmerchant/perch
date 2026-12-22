//! Acting on alerts: the user's rules, which review item sets one off, and
//! doing what it says: running a program, or pausing media players.
//!
//! What to run comes only from the rule, which only the user writes, in
//! Perch's own settings. What Frigate says (names, labels, AI text) is
//! not to be trusted with that: it reaches the program only as environment
//! variables, never in its arguments, and no shell is involved unless the
//! user names one as the program.

use crate::frigate::label_name;
use crate::model::{Review, ReviewUpdate, Severity, UpdateKind};
use crate::period::time_of_day;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// At most this many actions at once; more are dropped, not queued.
const MOST_RUNNING: usize = 4;
/// How long a program that ran too long has to stop when asked.
const GRACE: Duration = Duration::from_secs(2);
/// The most of any one value handed to a program, in characters.
const LONGEST_VALUE: usize = 2000;
/// How many (rule, review item) pairs to remember, so none acts twice.
const REMEMBERED: usize = 500;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Rule {
    pub on: bool,
    pub name: String,
    /// "alert", "detection", or "" for both.
    pub severity: String,
    /// "" for any, as with the next two.
    pub camera: String,
    pub label: String,
    pub zone: String,
    /// Between these times of day ("22:00"), over midnight when `to` comes
    /// first; at any time when both are empty.
    pub from: String,
    pub to: String,
    /// "run" or "pause".
    pub action: String,
    pub program: String,
    pub args: Vec<String>,
    /// Stop the program after this many seconds.
    pub timeout: i32,
    /// Act at most once in this many seconds.
    pub every: i32,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            on: true,
            name: String::new(),
            severity: "alert".into(),
            camera: String::new(),
            label: String::new(),
            zone: String::new(),
            from: String::new(),
            to: String::new(),
            action: "run".into(),
            program: String::new(),
            args: Vec::new(),
            timeout: 30,
            every: 10,
        }
    }
}

/// The rules in the setting; none when it can't be read.
pub fn parse(rules: &str) -> Vec<Rule> {
    serde_json::from_str(rules).unwrap_or_default()
}

pub fn to_setting(rules: &[Rule]) -> String {
    serde_json::to_string(rules).unwrap_or_else(|_| "[]".into())
}

/// Minutes since midnight, for "22:00".
fn minutes(text: &str) -> Option<u32> {
    time_of_day(text.trim()).map(|(h, m, _)| h * 60 + m)
}

impl Rule {
    fn window(&self) -> Option<(u32, u32)> {
        Some((minutes(&self.from)?, minutes(&self.to)?))
    }

    /// What is wrong with it, for the user, if anything.
    pub fn problem(&self, sandbox: Sandbox) -> Option<String> {
        let timed = !(self.from.trim().is_empty() && self.to.trim().is_empty());
        if timed && self.window().is_none() {
            return Some("Write both times as 22:00, or leave both empty.".into());
        }
        if self.action == "pause" {
            return (sandbox == Sandbox::Snap)
                .then(|| "The Snap can't reach media players.".to_owned());
        }
        if sandbox != Sandbox::None {
            return Some("Perch can't run programs from inside a Flatpak or Snap.".into());
        }
        let program = self.program.trim();
        if program.is_empty() {
            return Some("Choose a program to run.".into());
        }
        find_program(program)
            .is_none()
            .then(|| format!("There is no program {program}."))
    }

    /// Whether a review item sets it off at `minute` of the day.
    fn matches(&self, item: &Review, minute: u32) -> bool {
        let severity = match item.severity {
            Severity::Alert => "alert",
            Severity::Detection => "detection",
            Severity::Other => return false,
        };
        let any = |want: &str, have: &[&[String]]| {
            want.is_empty()
                || have
                    .iter()
                    .copied()
                    .flatten()
                    .any(|h| h.strip_suffix("-verified").unwrap_or(h) == want)
        };
        let in_time = match self.window() {
            Some((from, to)) if from <= to => (from..to).contains(&minute),
            Some((from, to)) => minute >= from || minute < to,
            // Half a window, or nonsense, is not "always".
            None => self.from.trim().is_empty() && self.to.trim().is_empty(),
        };
        self.on
            && in_time
            && (self.severity.is_empty() || self.severity == severity)
            && (self.camera.is_empty() || self.camera == item.camera)
            && any(&self.label, &[&item.data.objects, &item.data.audio])
            && any(&self.zone, &[&item.data.zones])
    }

    /// Its name, or what it does.
    pub fn title(&self) -> String {
        if !self.name.trim().is_empty() {
            self.name.trim().to_owned()
        } else if self.action == "pause" {
            "Pause media players".into()
        } else {
            let program = self.program.trim();
            format!("Run {}", program.rsplit('/').next().unwrap_or(program))
        }
    }

    /// When it acts, in a line.
    pub fn when(&self) -> String {
        let mut parts = vec![match self.severity.as_str() {
            "alert" => "Alerts".to_owned(),
            "detection" => "Detections".to_owned(),
            _ => "Alerts and detections".to_owned(),
        }];
        for name in [&self.label, &self.camera, &self.zone] {
            if !name.is_empty() {
                parts.push(label_name(name));
            }
        }
        if self.window().is_some() {
            parts.push(format!("{}–{}", self.from.trim(), self.to.trim()));
        }
        parts.join(" · ")
    }
}

/// The rules as rows for the settings page.
pub fn rows(rules: &str) -> Vec<Value> {
    parse(rules)
        .iter()
        .enumerate()
        .map(|(key, r)| json!({"key": key, "on": r.on, "title": r.title(), "when": r.when()}))
        .collect()
}

/// The rules with `change` made to one.
pub fn changed(rules: &str, key: i32, change: impl FnOnce(&mut Vec<Rule>, usize)) -> String {
    let mut rules = parse(rules);
    if let Some(i) = usize::try_from(key).ok().filter(|i| *i < rules.len()) {
        change(&mut rules, i);
    }
    to_setting(&rules)
}

/// What confines Perch, if anything does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sandbox {
    None,
    Flatpak,
    Snap,
}

pub fn sandbox() -> Sandbox {
    if Path::new("/.flatpak-info").exists() {
        Sandbox::Flatpak
    } else if std::env::var_os("SNAP").is_some() {
        Sandbox::Snap
    } else {
        Sandbox::None
    }
}

/// The program's file: a full path, one from the home folder (`~/`), or a
/// name to look for in `PATH`.
fn find_program(program: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let runs = |p: &PathBuf| {
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    if let Some(rest) = program.strip_prefix("~/") {
        let home = std::env::var_os("HOME")?;
        return Some(PathBuf::from(home).join(rest)).filter(runs);
    }
    if program.contains('/') {
        return Some(PathBuf::from(program)).filter(|p| p.is_absolute() && runs(p));
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(program))
        .find(runs)
}

/// Frigate's text made fit to hand over: on one line, and not too long.
fn plain(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(LONGEST_VALUE)
        .collect()
}

/// What a program is told about the review item, as environment variables.
fn environment(rule: &Rule, item: &Review) -> Vec<(&'static str, String)> {
    let meta = item.data.metadata.clone().unwrap_or_default();
    vec![
        ("PERCH_RULE", plain(&rule.title())),
        ("PERCH_ID", plain(&item.id)),
        (
            "PERCH_SEVERITY",
            match item.severity {
                Severity::Alert => "alert",
                Severity::Detection => "detection",
                Severity::Other => "",
            }
            .to_owned(),
        ),
        ("PERCH_CAMERA", plain(&item.camera)),
        ("PERCH_OBJECTS", plain(&item.data.objects.join(","))),
        ("PERCH_SOUNDS", plain(&item.data.audio.join(","))),
        ("PERCH_ZONES", plain(&item.data.zones.join(","))),
        ("PERCH_START", format!("{:.0}", item.start_time.floor())),
        ("PERCH_TITLE", plain(&meta.title)),
        ("PERCH_SUMMARY", plain(&meta.short_summary)),
    ]
}

/// Run a program to its end, or until `timeout`, when it and what it
/// started are stopped.
fn run_program(
    program: &str,
    args: &[String],
    environment: Vec<(&'static str, String)>,
    timeout: Duration,
) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    let file = find_program(program).ok_or_else(|| format!("there is no program {program}"))?;
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut command = Command::new(file);
    command
        .args(args)
        .envs(environment)
        // Meant for Perch's own window.
        .env_remove("XDG_ACTIVATION_TOKEN")
        .current_dir(home.filter(|h| h.is_dir()).unwrap_or_else(|| "/".into()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        // A group of its own, so all of it can be stopped.
        .process_group(0);
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let started = Instant::now();
    let mut pause = Duration::from_millis(10);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("it failed ({status})")),
            Ok(None) => {}
            Err(e) => return Err(e.to_string()),
        }
        if started.elapsed() >= timeout {
            break;
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(250));
    }
    // The child is not waited for until both signals are sent, so its
    // number, and so its group's, cannot have passed to another process.
    let group = i32::try_from(child.id())
        .ok()
        .and_then(rustix::process::Pid::from_raw);
    if let Some(group) = group {
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::TERM);
        std::thread::sleep(GRACE);
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    }
    let _ = child.wait();
    Err(format!(
        "it was stopped after {} seconds",
        timeout.as_secs()
    ))
}

/// Pause every media player that is playing, over MPRIS, but Perch's own.
fn pause_players() -> Result<(), String> {
    use dbus::arg::Variant;
    use dbus::channel::{BusType, Channel};
    use dbus::Message;
    const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
    const PATH: &str = "/org/mpris/MediaPlayer2";
    let bus = Channel::get_private(BusType::Session).map_err(|e| e.to_string())?;
    let ask = |message: Message| {
        bus.send_with_reply_and_block(message, Duration::from_secs(2))
            .map_err(|e| e.to_string())
    };
    let names = Message::new_method_call(
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "ListNames",
    )?;
    let names: Vec<String> = ask(names)?.read1().map_err(|e| e.to_string())?;
    let mut failed = None;
    for name in names
        .iter()
        .filter(|n| n.starts_with("org.mpris.MediaPlayer2.") && **n != crate::recording::bus_name())
    {
        let get = Message::new_method_call(
            name.as_str(),
            PATH,
            "org.freedesktop.DBus.Properties",
            "Get",
        )?
        .append2(PLAYER, "PlaybackStatus");
        let playing = ask(get).is_ok_and(|answer| {
            answer
                .read1::<Variant<String>>()
                .is_ok_and(|v| v.0 == "Playing")
        });
        if playing {
            let pause = Message::new_method_call(name.as_str(), PATH, PLAYER, "Pause")?;
            if let Err(e) = ask(pause) {
                failed = Some(e);
            }
        }
    }
    failed.map_or(Ok(()), Err)
}

/// How an action went.
pub struct Outcome {
    pub title: String,
    pub error: Option<String>,
}

type Report = Arc<dyn Fn(Outcome) + Send + Sync>;

#[derive(Default)]
struct State {
    rules: Vec<Rule>,
    /// Rule numbers and review items that have acted, oldest first.
    acted: VecDeque<(usize, String)>,
    /// When each rule last acted.
    last: HashMap<usize, Instant>,
    running: usize,
}

/// Holds the rules and acts on them. No thread but those of the actions
/// under way.
pub struct Engine {
    state: Mutex<State>,
    report: Report,
}

impl Engine {
    pub fn new(report: impl Fn(Outcome) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::default(),
            report: Arc::new(report),
        })
    }

    pub fn set_rules(&self, rules: Vec<Rule>) {
        let mut state = crate::sync::lock(&self.state);
        state.rules = rules;
        state.acted.clear();
        state.last.clear();
    }

    /// The rules a review update sets off, at `minute` of the day: each
    /// once for an item, as soon as the item matches (it may gain objects
    /// and zones, or become an alert, after it starts), and no more often
    /// than the rule allows.
    fn due(&self, update: &ReviewUpdate, minute: u32, now: Instant) -> Vec<Rule> {
        if !matches!(
            update.kind,
            UpdateKind::New | UpdateKind::Update | UpdateKind::End
        ) {
            return Vec::new();
        }
        let item = &update.after;
        let mut state = crate::sync::lock(&self.state);
        let State {
            rules, acted, last, ..
        } = &mut *state;
        let mut due = Vec::new();
        for (i, rule) in rules.iter().enumerate() {
            if !rule.matches(item, minute) || acted.iter().any(|(r, id)| *r == i && *id == item.id)
            {
                continue;
            }
            acted.push_back((i, item.id.clone()));
            if acted.len() > REMEMBERED {
                acted.pop_front();
            }
            let every = Duration::from_secs(u64::try_from(rule.every).unwrap_or(0));
            if last.get(&i).is_some_and(|t| now.duration_since(*t) < every) {
                log::info!("alert action \"{}\": too soon after the last", rule.title());
                continue;
            }
            last.insert(i, now);
            due.push(rule.clone());
        }
        due
    }

    pub fn handle(self: &Arc<Self>, update: &ReviewUpdate, minute: u32) {
        for rule in self.due(update, minute, Instant::now()) {
            self.act(rule, update.after.clone());
        }
    }

    /// Do what `rule` says about `item`, on a thread of its own.
    pub fn act(self: &Arc<Self>, rule: Rule, item: Review) {
        {
            let mut state = crate::sync::lock(&self.state);
            if state.running >= MOST_RUNNING {
                drop(state);
                self.done(&rule, Err("too many actions are still running".into()));
                return;
            }
            state.running += 1;
        }
        let engine = Arc::clone(self);
        let started = std::thread::Builder::new()
            .name("alert-action".into())
            .spawn(move || {
                let result = perform(&rule, &item);
                crate::sync::lock(&engine.state).running -= 1;
                engine.done(&rule, result);
            });
        if let Err(e) = started {
            crate::sync::lock(&self.state).running -= 1;
            log::warn!("could not start an alert action: {e}");
        }
    }

    fn done(&self, rule: &Rule, result: Result<(), String>) {
        let title = rule.title();
        match &result {
            Ok(()) => log::info!("alert action \"{title}\": done"),
            Err(e) => log::warn!("alert action \"{title}\": {e}"),
        }
        (self.report)(Outcome {
            title,
            error: result.err(),
        });
    }
}

fn perform(rule: &Rule, item: &Review) -> Result<(), String> {
    if let Some(problem) = rule.problem(sandbox()) {
        return Err(problem);
    }
    if rule.action == "pause" {
        return pause_players();
    }
    let timeout = Duration::from_secs(u64::try_from(rule.timeout.clamp(1, 3600)).unwrap_or(30));
    run_program(
        rule.program.trim(),
        &rule.args,
        environment(rule, item),
        timeout,
    )
}

/// A made-up review item that `rule` would act on, for trying it out.
pub fn sample(rule: &Rule, now: f64) -> Review {
    let or = |s: &str, other: &str| if s.is_empty() { other } else { s }.to_owned();
    crate::model::from_value(&json!({
        "id": "test",
        "camera": or(&rule.camera, "test_camera"),
        "severity": or(&rule.severity, "alert"),
        "start_time": now,
        "data": {"objects": [or(&rule.label, "person")], "zones": [or(&rule.zone, "test_zone")]},
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::from_value;

    fn update(
        kind: &str,
        id: &str,
        severity: &str,
        objects: &[&str],
        zones: &[&str],
    ) -> ReviewUpdate {
        from_value(&json!({"type": kind, "after": {
            "id": id, "camera": "front_door", "severity": severity, "start_time": 100.5,
            "data": {"objects": objects, "zones": zones, "audio": ["bark"]},
        }}))
    }

    fn engine(rules: Vec<Rule>) -> Arc<Engine> {
        let e = Engine::new(|_| {});
        e.set_rules(rules);
        e
    }

    fn matches(rule: &Rule, minute: u32) -> bool {
        let u = update("new", "a", "alert", &["person-verified"], &["porch"]);
        rule.matches(&u.after, minute)
    }

    #[test]
    fn rules_match_on_every_part() {
        let rule = Rule::default();
        assert!(matches(&rule, 0));
        let with = |f: &dyn Fn(&mut Rule)| {
            let mut r = Rule::default();
            f(&mut r);
            matches(&r, 0)
        };
        assert!(with(&|r| r.label = "person".into()));
        assert!(with(&|r| r.label = "bark".into()));
        assert!(!with(&|r| r.label = "car".into()));
        assert!(with(&|r| r.camera = "front_door".into()));
        assert!(!with(&|r| r.camera = "garage".into()));
        assert!(with(&|r| r.zone = "porch".into()));
        assert!(!with(&|r| r.zone = "drive".into()));
        assert!(!with(&|r| r.severity = "detection".into()));
        assert!(with(&|r| r.severity = String::new()));
        assert!(!with(&|r| r.on = false));
    }

    #[test]
    fn times_of_day_go_over_midnight() {
        let night = Rule {
            from: "22:00".into(),
            to: "06:30".into(),
            ..Rule::default()
        };
        assert!(matches(&night, 23 * 60));
        assert!(matches(&night, 6 * 60 + 29));
        assert!(!matches(&night, 6 * 60 + 30));
        assert!(!matches(&night, 12 * 60));
        let day = Rule {
            from: "09:00".into(),
            to: "17:00".into(),
            ..Rule::default()
        };
        assert!(matches(&day, 9 * 60) && !matches(&day, 17 * 60));
        // One time alone, or nonsense, never acts, and says why.
        for (from, to) in [("22:00", ""), ("later", "06:00")] {
            let half = Rule {
                from: from.into(),
                to: to.into(),
                action: "pause".into(),
                ..Rule::default()
            };
            assert!(!matches(&half, 23 * 60));
            assert!(half.problem(Sandbox::None).is_some());
        }
    }

    #[test]
    fn a_rule_acts_once_for_an_item_when_it_first_matches() {
        let e = engine(vec![Rule {
            zone: "porch".into(),
            every: 0,
            ..Rule::default()
        }]);
        let now = Instant::now();
        let due = |u: &ReviewUpdate| e.due(u, 0, now).len();
        assert_eq!(due(&update("new", "a", "detection", &["person"], &[])), 0);
        assert_eq!(due(&update("update", "a", "alert", &["person"], &[])), 0);
        assert_eq!(
            due(&update("genai", "a", "alert", &["person"], &["porch"])),
            0
        );
        assert_eq!(
            due(&update("update", "a", "alert", &["person"], &["porch"])),
            1
        );
        assert_eq!(
            due(&update("end", "a", "alert", &["person"], &["porch"])),
            0
        );
        assert_eq!(
            due(&update("new", "b", "alert", &["person"], &["porch"])),
            1
        );
    }

    #[test]
    fn a_rule_waits_between_items() {
        let e = engine(vec![Rule {
            every: 60,
            ..Rule::default()
        }]);
        let now = Instant::now();
        let new = |id: &str| update("new", id, "alert", &["person"], &[]);
        assert_eq!(e.due(&new("a"), 0, now).len(), 1);
        assert_eq!(e.due(&new("b"), 0, now + Duration::from_secs(59)).len(), 0);
        // The one left out does not act late.
        assert_eq!(e.due(&new("b"), 0, now + Duration::from_secs(61)).len(), 0);
        assert_eq!(e.due(&new("c"), 0, now + Duration::from_secs(61)).len(), 1);
    }

    #[test]
    fn memory_of_past_items_is_bounded() {
        let e = engine(vec![Rule {
            every: 0,
            ..Rule::default()
        }]);
        for i in 0..REMEMBERED * 2 {
            e.due(
                &update("new", &i.to_string(), "alert", &[], &[]),
                0,
                Instant::now(),
            );
        }
        assert_eq!(crate::sync::lock(&e.state).acted.len(), REMEMBERED);
    }

    #[test]
    fn sandboxes_run_no_programs() {
        let run = Rule {
            program: "sh".into(),
            ..Rule::default()
        };
        assert_eq!(run.problem(Sandbox::None), None);
        assert!(run.problem(Sandbox::Flatpak).is_some());
        assert!(run.problem(Sandbox::Snap).is_some());
        let pause = Rule {
            action: "pause".into(),
            ..Rule::default()
        };
        assert_eq!(pause.problem(Sandbox::Flatpak), None);
        assert!(pause.problem(Sandbox::Snap).is_some());
    }

    #[test]
    fn programs_are_found_by_name_or_full_path_only() {
        let sh = find_program("sh").unwrap();
        assert!(sh.is_absolute());
        assert_eq!(find_program(sh.to_str().unwrap()), Some(sh));
        assert_eq!(find_program("./sh"), None);
        assert_eq!(find_program("no-such-program-here"), None);
        assert_eq!(find_program("sh; true"), None);
        // A file that isn't a program.
        assert_eq!(
            find_program(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")),
            None
        );
    }

    /// The program gets Frigate's text as it is, in its environment, and
    /// nothing in it is run.
    #[test]
    fn hostile_text_is_only_data() {
        let dir = std::env::temp_dir().join(format!("perch-actions-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (out, trap) = (dir.join("out"), dir.join("trap"));
        let nasty = format!(
            "$(touch {0}); `touch {0}` '\" && touch {0}\n\0-rf",
            trap.display()
        );
        let mut item = update("new", "a", "alert", &["person"], &[]).after;
        item.camera.clone_from(&nasty);
        item.data.objects = vec![nasty.clone()];
        let rule = Rule {
            program: "sh".into(),
            args: vec![
                "-c".into(),
                "printf '%s' \"$PERCH_CAMERA|$PERCH_OBJECTS|$#\" > \"$1\"".into(),
                "sh".into(),
                out.display().to_string(),
            ],
            ..Rule::default()
        };
        run_program(
            "sh",
            &rule.args,
            environment(&rule, &item),
            Duration::from_secs(20),
        )
        .unwrap();
        let said = std::fs::read_to_string(&out).unwrap();
        let clean = nasty.replace(['\n', '\0'], " ");
        assert_eq!(said, format!("{clean}|{clean}|1"));
        assert!(!trap.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failures_and_overruns_are_told() {
        let run = |script: &str, secs| {
            run_program(
                "sh",
                &["-c".into(), script.into()],
                Vec::new(),
                Duration::from_secs(secs),
            )
        };
        assert!(run("exit 0", 20).is_ok());
        assert!(run("exit 3", 20).unwrap_err().contains('3'));
        let start = Instant::now();
        // It ignores being asked, and has a child: both go.
        assert!(run("trap '' TERM; sleep 60; sleep 60", 1)
            .unwrap_err()
            .contains("stopped after 1"));
        assert!(start.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn only_so_many_run_at_once() {
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        let e = Engine::new(move |o: Outcome| {
            let _ = crate::sync::lock(&tx).send(o.error);
        });
        let slow = Rule {
            program: "sleep".into(),
            args: vec!["1".into()],
            ..Rule::default()
        };
        for _ in 0..=MOST_RUNNING {
            e.act(slow.clone(), sample(&slow, 0.0));
        }
        let results: Vec<_> = rx.iter().take(MOST_RUNNING + 1).collect();
        assert_eq!(results.iter().filter(|r| r.is_some()).count(), 1);
        assert_eq!(crate::sync::lock(&e.state).running, 0);
    }

    #[test]
    fn settings_round_trip_and_junk_is_no_rules() {
        let rule = Rule {
            name: "Lamp".into(),
            args: vec!["a b".into(), "c".into()],
            ..Rule::default()
        };
        let text = to_setting(std::slice::from_ref(&rule));
        assert_eq!(parse(&text), vec![rule]);
        assert!(parse("junk").is_empty() && parse("").is_empty());
        // Fields missing from an older setting get their defaults.
        assert_eq!(parse("[{}]"), vec![Rule::default()]);
        let off = changed(&text, 0, |r, i| r[i].on = false);
        assert!(!parse(&off)[0].on);
        assert_eq!(changed(&text, 7, |r, i| r[i].on = false), text);
        assert_eq!(rows(&text)[0]["title"], "Lamp");
        assert_eq!(rows(&text)[0]["when"], "Alerts");
    }
}
