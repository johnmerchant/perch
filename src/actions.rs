use crate::bus::{At, Bus};
use crate::frigate::label_name;
use crate::model::{Review, ReviewUpdate, Severity, UpdateKind};
use crate::period::time_of_day;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MOST_RUNNING_AT_ONCE: usize = 4;
const TIME_TO_STOP_WHEN_ASKED: Duration = Duration::from_secs(2);
const LONGEST_VALUE_CHARS: usize = 2000;
const REMEMBERED_ACTS: usize = 500;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Rule {
    pub on: bool,
    pub name: String,
    pub severity: String,
    pub camera: String,
    pub label: String,
    pub zone: String,
    pub from: String,
    pub to: String,
    pub action: String,
    pub program: String,
    pub args: Vec<String>,
    #[serde(rename = "timeout")]
    pub timeout_seconds: i32,
    #[serde(rename = "every")]
    pub least_seconds_between: i32,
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
            timeout_seconds: 30,
            least_seconds_between: 10,
        }
    }
}

pub fn parse(rules: &str) -> Vec<Rule> {
    serde_json::from_str(rules).unwrap_or_default()
}

pub fn to_setting(rules: &[Rule]) -> String {
    serde_json::to_string(rules).unwrap_or_else(|_| "[]".into())
}

fn minutes_since_midnight(text: &str) -> Option<u32> {
    time_of_day(text.trim()).map(|(h, m, _)| h * 60 + m)
}

impl Rule {
    fn window(&self) -> Option<(u32, u32)> {
        Some((
            minutes_since_midnight(&self.from)?,
            minutes_since_midnight(&self.to)?,
        ))
    }

    fn asks_for_a_time(&self) -> bool {
        !(self.from.trim().is_empty() && self.to.trim().is_empty())
    }

    pub fn problem(&self, sandbox: Sandbox) -> Option<String> {
        if self.asks_for_a_time() && self.window().is_none() {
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

    fn matches(&self, item: &Review, minute_of_day: u32) -> bool {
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
            Some((from, to)) if from <= to => (from..to).contains(&minute_of_day),
            Some((from, to)) => minute_of_day >= from || minute_of_day < to,
            None => !self.asks_for_a_time(),
        };
        self.on
            && in_time
            && (self.severity.is_empty() || self.severity == severity)
            && (self.camera.is_empty() || self.camera == item.camera)
            && any(&self.label, &[&item.data.objects, &item.data.audio])
            && any(&self.zone, &[&item.data.zones])
    }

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

pub fn rows(rules: &str) -> Vec<Value> {
    parse(rules)
        .iter()
        .enumerate()
        .map(|(key, r)| json!({"key": key, "on": r.on, "title": r.title(), "when": r.when()}))
        .collect()
}

pub fn changed(rules: &str, key: i32, change: impl FnOnce(&mut Vec<Rule>, usize)) -> String {
    let mut rules = parse(rules);
    if let Some(i) = usize::try_from(key).ok().filter(|i| *i < rules.len()) {
        change(&mut rules, i);
    }
    to_setting(&rules)
}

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

fn runs(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    file.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn find_in_absolute_folders(program: &str, folders: &OsStr) -> Option<PathBuf> {
    which::which_in_global(program, Some(folders))
        .ok()?
        .filter(|p| p.is_absolute())
        .find(|p| runs(p))
}

fn find_program(program: &str) -> Option<PathBuf> {
    if let Some(rest) = program.strip_prefix("~/") {
        let home = std::env::var_os("HOME")?;
        return Some(PathBuf::from(home).join(rest)).filter(|p| runs(p));
    }
    if program.contains('/') {
        return Some(PathBuf::from(program)).filter(|p| p.is_absolute() && runs(p));
    }
    find_in_absolute_folders(program, &std::env::var_os("PATH")?)
}

fn one_bounded_line(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(LONGEST_VALUE_CHARS)
        .collect()
}

fn environment(rule: &Rule, item: &Review) -> Vec<(&'static str, String)> {
    let meta = item.data.metadata.clone().unwrap_or_default();
    vec![
        ("PERCH_RULE", one_bounded_line(&rule.title())),
        ("PERCH_ID", one_bounded_line(&item.id)),
        (
            "PERCH_SEVERITY",
            match item.severity {
                Severity::Alert => "alert",
                Severity::Detection => "detection",
                Severity::Other => "",
            }
            .to_owned(),
        ),
        ("PERCH_CAMERA", one_bounded_line(&item.camera)),
        (
            "PERCH_OBJECTS",
            one_bounded_line(&item.data.objects.join(",")),
        ),
        ("PERCH_SOUNDS", one_bounded_line(&item.data.audio.join(","))),
        ("PERCH_ZONES", one_bounded_line(&item.data.zones.join(","))),
        ("PERCH_START", format!("{:.0}", item.start_time.floor())),
        ("PERCH_TITLE", one_bounded_line(&meta.title)),
        ("PERCH_SUMMARY", one_bounded_line(&meta.short_summary)),
    ]
}

fn stop_group_before_reaping_frees_its_number(child: &mut Child) {
    let group = i32::try_from(child.id())
        .ok()
        .and_then(rustix::process::Pid::from_raw);
    if let Some(group) = group {
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::TERM);
        std::thread::sleep(TIME_TO_STOP_WHEN_ASKED);
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    }
    let _ = child.wait();
}

fn run_program(
    program: &str,
    args: &[String],
    environment: Vec<(&'static str, String)>,
    timeout: Duration,
) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    const TOKEN_FOR_PERCHS_OWN_WINDOW: &str = "XDG_ACTIVATION_TOKEN";
    const A_GROUP_OF_ITS_OWN: i32 = 0;
    let file = find_program(program).ok_or_else(|| format!("there is no program {program}"))?;
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut command = Command::new(file);
    command
        .args(args)
        .envs(environment)
        .env_remove(TOKEN_FOR_PERCHS_OWN_WINDOW)
        .current_dir(home.filter(|h| h.is_dir()).unwrap_or_else(|| "/".into()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .process_group(A_GROUP_OF_ITS_OWN);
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
    stop_group_before_reaping_frees_its_number(&mut child);
    Err(format!(
        "it was stopped after {} seconds",
        timeout.as_secs()
    ))
}

fn pause_players_but_perchs_own() -> Result<(), String> {
    const WITHIN: Duration = Duration::from_secs(2);
    let bus = Bus::session().map_err(|e| e.to_string())?;
    let names = bus.names().map_err(|e| e.to_string())?;
    let mut failed = None;
    for name in names
        .iter()
        .filter(|n| n.starts_with("org.mpris.MediaPlayer2.") && **n != crate::recording::bus_name())
    {
        let player = At {
            service: name,
            path: "/org/mpris/MediaPlayer2",
            interface: "org.mpris.MediaPlayer2.Player",
        };
        let status = bus.property::<String>(player, "PlaybackStatus", WITHIN);
        if status.is_ok_and(|s| s == "Playing") {
            let paused = player.method("Pause").and_then(|m| bus.call(m, WITHIN));
            if let Err(e) = paused {
                failed = Some(e.to_string());
            }
        }
    }
    failed.map_or(Ok(()), Err)
}

pub struct Outcome {
    pub title: String,
    pub error: Option<String>,
}

type Report = Arc<dyn Fn(Outcome) + Send + Sync>;

type RuleAndItemId = (usize, String);

#[derive(Default)]
struct State {
    rules: Vec<Rule>,
    acted_oldest_first: VecDeque<RuleAndItemId>,
    last_acted: HashMap<usize, Instant>,
    running: usize,
}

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
        state.acted_oldest_first.clear();
        state.last_acted.clear();
    }

    fn due(&self, update: &ReviewUpdate, minute_of_day: u32, now: Instant) -> Vec<Rule> {
        if !matches!(
            update.kind,
            UpdateKind::New | UpdateKind::Update | UpdateKind::End
        ) {
            return Vec::new();
        }
        let item = &update.after;
        let mut state = crate::sync::lock(&self.state);
        let State {
            rules,
            acted_oldest_first,
            last_acted,
            ..
        } = &mut *state;
        let mut due = Vec::new();
        for (i, rule) in rules.iter().enumerate() {
            if !rule.matches(item, minute_of_day)
                || acted_oldest_first
                    .iter()
                    .any(|(r, id)| *r == i && *id == item.id)
            {
                continue;
            }
            acted_oldest_first.push_back((i, item.id.clone()));
            if acted_oldest_first.len() > REMEMBERED_ACTS {
                acted_oldest_first.pop_front();
            }
            let least_between =
                Duration::from_secs(u64::try_from(rule.least_seconds_between).unwrap_or(0));
            if last_acted
                .get(&i)
                .is_some_and(|t| now.duration_since(*t) < least_between)
            {
                log::info!("alert action \"{}\": too soon after the last", rule.title());
                continue;
            }
            last_acted.insert(i, now);
            due.push(rule.clone());
        }
        due
    }

    pub fn handle(self: &Arc<Self>, update: &ReviewUpdate, minute_of_day: u32) {
        for rule in self.due(update, minute_of_day, Instant::now()) {
            self.act(rule, update.after.clone());
        }
    }

    pub fn act(self: &Arc<Self>, rule: Rule, item: Review) {
        {
            let mut state = crate::sync::lock(&self.state);
            if state.running >= MOST_RUNNING_AT_ONCE {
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
        return pause_players_but_perchs_own();
    }
    let timeout =
        Duration::from_secs(u64::try_from(rule.timeout_seconds.clamp(1, 3600)).unwrap_or(30));
    run_program(
        rule.program.trim(),
        &rule.args,
        environment(rule, item),
        timeout,
    )
}

pub fn made_up_item(rule: &Rule, now: f64) -> Review {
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

    fn matches(rule: &Rule, minute_of_day: u32) -> bool {
        let u = update("new", "a", "alert", &["person-verified"], &["porch"]);
        rule.matches(&u.after, minute_of_day)
    }

    #[test]
    fn rules_match_on_every_part_and_an_empty_part_means_any() {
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
    }

    #[test]
    fn half_a_window_or_nonsense_never_acts_and_says_why() {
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
            least_seconds_between: 0,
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
    fn a_rule_waits_between_items_and_never_acts_late_on_one_left_out() {
        let e = engine(vec![Rule {
            least_seconds_between: 60,
            ..Rule::default()
        }]);
        let now = Instant::now();
        let new = |id: &str| update("new", id, "alert", &["person"], &[]);
        assert_eq!(e.due(&new("a"), 0, now).len(), 1);
        assert_eq!(e.due(&new("b"), 0, now + Duration::from_secs(59)).len(), 0);
        assert_eq!(e.due(&new("b"), 0, now + Duration::from_secs(61)).len(), 0);
        assert_eq!(e.due(&new("c"), 0, now + Duration::from_secs(61)).len(), 1);
    }

    #[test]
    fn memory_of_past_items_is_bounded() {
        let e = engine(vec![Rule {
            least_seconds_between: 0,
            ..Rule::default()
        }]);
        for i in 0..REMEMBERED_ACTS * 2 {
            e.due(
                &update("new", &i.to_string(), "alert", &[], &[]),
                0,
                Instant::now(),
            );
        }
        assert_eq!(
            crate::sync::lock(&e.state).acted_oldest_first.len(),
            REMEMBERED_ACTS
        );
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
        let not_executable = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
        assert_eq!(find_program(not_executable), None);
    }

    #[test]
    fn a_program_is_never_taken_from_a_relative_folder_in_path() {
        let tools = concat!(env!("CARGO_MANIFEST_DIR"), "/tools");
        let found = |folders: &str| find_in_absolute_folders("check.sh", OsStr::new(folders));
        for relative in ["tools", "./tools", ":tools"] {
            assert_eq!(found(relative), None, "{relative}");
        }
        let check = PathBuf::from(tools).join("check.sh");
        assert_eq!(found(&format!("tools:{tools}")), Some(check));
    }

    #[test]
    fn values_for_a_program_are_one_line_and_bounded() {
        assert_eq!(one_bounded_line("a\nb\0c"), "a b c");
        let long = "é".repeat(LONGEST_VALUE_CHARS + 1);
        assert_eq!(one_bounded_line(&long).chars().count(), LONGEST_VALUE_CHARS);
    }

    #[test]
    fn a_programs_arguments_are_only_the_rules_and_no_shell_reads_them() {
        let dir = std::env::temp_dir().join(format!("perch-arguments-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let literal = "$PERCH_CAMERA;$(id) *";
        let rule = Rule {
            program: "touch".into(),
            args: vec![dir.join(literal).display().to_string()],
            ..Rule::default()
        };
        let mut item = update("new", "a", "alert", &["person"], &[]).after;
        item.camera = dir.join("from-frigate").display().to_string();
        perform(&rule, &item).unwrap();
        let made: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|f| f.unwrap().file_name())
            .collect();
        assert_eq!(made, [literal]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn frigates_text_reaches_a_program_only_as_environment_and_is_never_run() {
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
        let ignores_term_and_has_a_child = "trap '' TERM; sleep 60; sleep 60";
        assert!(run(ignores_term_and_has_a_child, 1)
            .unwrap_err()
            .contains("stopped after 1"));
        assert!(start.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn a_program_that_overruns_is_killed_with_its_children() {
        let beats = std::env::temp_dir().join(format!("perch-beats-{}", std::process::id()));
        let child_keeps_writing =
            "trap '' TERM; (while :; do echo >> \"$1\"; sleep 0.05; done) & wait";
        let args = [
            "-c".into(),
            child_keeps_writing.into(),
            "sh".into(),
            beats.display().to_string(),
        ];
        run_program("sh", &args, Vec::new(), Duration::from_secs(1)).unwrap_err();
        let written = || std::fs::metadata(&beats).unwrap().len();
        let when_stopped = written();
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(written(), when_stopped);
        std::fs::remove_file(beats).unwrap();
    }

    #[test]
    fn actions_beyond_the_most_at_once_are_dropped_not_queued() {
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
        for _ in 0..=MOST_RUNNING_AT_ONCE {
            e.act(slow.clone(), made_up_item(&slow, 0.0));
        }
        let results: Vec<_> = rx.iter().take(MOST_RUNNING_AT_ONCE + 1).collect();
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
        let off = changed(&text, 0, |r, i| r[i].on = false);
        assert!(!parse(&off)[0].on);
        assert_eq!(changed(&text, 7, |r, i| r[i].on = false), text);
        assert_eq!(rows(&text)[0]["title"], "Lamp");
        assert_eq!(rows(&text)[0]["when"], "Alerts");
    }

    #[test]
    fn fields_missing_from_an_older_setting_get_defaults() {
        assert_eq!(parse("[{}]"), vec![Rule::default()]);
    }

    #[test]
    fn seconds_keep_their_names_in_the_setting() {
        let rule = &parse(r#"[{"timeout": 5, "every": 7}]"#)[0];
        assert_eq!((rule.timeout_seconds, rule.least_seconds_between), (5, 7));
        let saved: Value = serde_json::from_str(&to_setting(std::slice::from_ref(rule))).unwrap();
        assert_eq!(
            (&saved[0]["timeout"], &saved[0]["every"]),
            (&json!(5), &json!(7))
        );
    }
}
