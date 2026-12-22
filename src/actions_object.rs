//! `AlertActions`: acts on Frigate's alerts by the user's rules while
//! turned on, and changes the rules for the settings page. `AlertRule`: one
//! rule being written. The rules and what they do are in `actions`.

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module, so the crate's
// `unsafe_code = "deny"` is lifted for this file only.
#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns
)]

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// Listen for alerts, and act on them. Off, nothing is listening.
        #[qproperty(bool, active, READ, WRITE = set_active, NOTIFY)]
        /// The setting that holds the rules (`AppSettings.alertRules`).
        #[qproperty(QString, rules, READ, WRITE = set_rules, NOTIFY)]
        /// {key, on, title, when}; `key` names one to the functions below.
        #[qproperty(QVariant, rows)]
        /// Perch may run programs: not from inside a Flatpak or Snap.
        #[qproperty(bool, can_run, cxx_name = "canRun")]
        /// How the last action went, for showing; "" before the first.
        #[qproperty(QString, last)]
        #[qproperty(bool, last_failed, cxx_name = "lastFailed")]
        type AlertActions = super::AlertActionsRust;

        #[cxx_name = "setActive"]
        fn set_active(self: Pin<&mut Self>, active: bool);
        #[cxx_name = "setRules"]
        fn set_rules(self: Pin<&mut Self>, rules: QString);

        /// The setting without the rule `key`...
        #[qinvokable]
        #[cxx_name = "withoutRule"]
        fn without_rule(&self, key: i32) -> QString;
        /// ... or with it turned on or off.
        #[qinvokable]
        #[cxx_name = "withRuleOn"]
        fn with_rule_on(&self, key: i32, on: bool) -> QString;

        /// Do now what a rule says (`AlertRule.json`), with a made-up alert.
        #[qinvokable]
        fn test(self: Pin<&mut Self>, rule: &QString);
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, name)]
        /// "alert", "detection", or "" for both.
        #[qproperty(QString, severity)]
        /// "" for any.
        #[qproperty(QString, camera)]
        #[qproperty(QString, label)]
        #[qproperty(QString, zone)]
        /// Times of day, "22:00"; both empty for any time.
        #[qproperty(QString, from)]
        #[qproperty(QString, to)]
        /// "run" or "pause".
        #[qproperty(QString, action)]
        #[qproperty(QString, program)]
        /// One argument a line.
        #[qproperty(QString, arguments)]
        /// Seconds.
        #[qproperty(i32, timeout)]
        #[qproperty(i32, every)]
        /// What `check` found wrong, for showing.
        #[qproperty(QString, problem)]
        type AlertRule = super::AlertRuleRust;

        /// Take the rule `key` from the setting; a new one's defaults when
        /// there is no such rule.
        #[qinvokable]
        fn load(self: Pin<&mut Self>, rules: &QString, key: i32);
        /// Whether it can be saved; `problem` says why not.
        #[qinvokable]
        fn check(self: Pin<&mut Self>) -> bool;
        /// The setting with this in place of the rule loaded, or added.
        #[qinvokable]
        #[cxx_name = "savedIn"]
        fn saved_in(&self, rules: &QString) -> QString;
        /// The rule alone, for `AlertActions.test`.
        #[qinvokable]
        fn json(&self) -> QString;
        /// `list`, with `current` in it even if the server doesn't have it
        /// (now), so a rule about it still shows what it is about.
        #[qinvokable]
        fn choices(&self, list: &QStringList, current: &QString) -> QStringList;
        /// The path of a file:// URL, from the file dialog.
        #[qinvokable]
        #[cxx_name = "localPath"]
        fn local_path(&self, url: &QString) -> QString;
    }

    impl cxx_qt::Threading for AlertActions {}
    impl cxx_qt::Initialize for AlertActions {}
    impl cxx_qt::Initialize for AlertRule {}
}

use crate::actions::{self, Engine, Outcome, Rule, Sandbox};
use crate::feed;
use crate::variant::{string_list, to_variant};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QDateTime, QString, QStringList, QUrl, QVariant};
use serde_json::Value;
use std::sync::Arc;

#[derive(Default)]
pub struct AlertActionsRust {
    active: bool,
    rules: QString,
    rows: QVariant,
    can_run: bool,
    last: QString,
    last_failed: bool,
    /// Made when first needed.
    engine: Option<Arc<Engine>>,
    /// Only while active.
    feed: Option<feed::Subscription>,
}

impl cxx_qt::Initialize for qobject::AlertActions {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut()
            .set_can_run(actions::sandbox() == Sandbox::None);
        self.set_rows(to_variant(&Value::Array(Vec::new())));
    }
}

/// Minutes since midnight, local time.
fn minute_now() -> u32 {
    let ms = QDateTime::current_date_time()
        .time()
        .msecs_since_start_of_day();
    u32::try_from(ms / 60_000).unwrap_or(0)
}

impl qobject::AlertActions {
    fn engine(mut self: Pin<&mut Self>) -> Arc<Engine> {
        if let Some(engine) = &self.engine {
            return Arc::clone(engine);
        }
        let qt_thread = self.qt_thread();
        let engine = Engine::new(move |outcome| {
            let _ = qt_thread.queue(move |this| this.show(&outcome));
        });
        engine.set_rules(actions::parse(&self.rules.to_string()));
        self.as_mut().rust_mut().engine = Some(Arc::clone(&engine));
        engine
    }

    fn show(mut self: Pin<&mut Self>, outcome: &Outcome) {
        let text = match &outcome.error {
            None => format!("{}: done.", outcome.title),
            Some(e) => format!("{}: {e}", outcome.title),
        };
        self.as_mut().set_last_failed(outcome.error.is_some());
        self.set_last(QString::from(text.as_str()));
    }

    pub fn set_active(mut self: Pin<&mut Self>, active: bool) {
        if self.active == active {
            return;
        }
        self.as_mut().rust_mut().active = active;
        let feed = active.then(|| {
            let engine = self.as_mut().engine();
            feed::subscribe(move |news| {
                if let feed::News::Review(update) = news {
                    engine.handle(&crate::model::from_value(update), minute_now());
                }
            })
        });
        self.as_mut().rust_mut().feed = feed;
        self.active_changed();
    }

    pub fn set_rules(mut self: Pin<&mut Self>, rules: QString) {
        if self.rules == rules {
            return;
        }
        let text = rules.to_string();
        self.as_mut().rust_mut().rules = rules;
        if let Some(engine) = &self.engine {
            engine.set_rules(actions::parse(&text));
        }
        self.as_mut()
            .set_rows(to_variant(&Value::Array(actions::rows(&text))));
        self.rules_changed();
    }

    pub fn without_rule(&self, key: i32) -> QString {
        let rules = actions::changed(&self.rules.to_string(), key, |rules, i| {
            rules.remove(i);
        });
        QString::from(rules.as_str())
    }

    pub fn with_rule_on(&self, key: i32, on: bool) -> QString {
        let rules = actions::changed(&self.rules.to_string(), key, |rules, i| rules[i].on = on);
        QString::from(rules.as_str())
    }

    pub fn test(self: Pin<&mut Self>, rule: &QString) {
        let Ok(rule) = serde_json::from_str::<Rule>(&rule.to_string()) else {
            return;
        };
        let now = crate::frigate::secs_f64(QDateTime::current_secs_since_epoch());
        let item = actions::sample(&rule, now);
        self.engine().act(rule, item);
    }
}

#[derive(Default)]
pub struct AlertRuleRust {
    name: QString,
    severity: QString,
    camera: QString,
    label: QString,
    zone: QString,
    from: QString,
    to: QString,
    action: QString,
    program: QString,
    arguments: QString,
    timeout: i32,
    every: i32,
    problem: QString,
    /// The rule loaded, whose place this takes; None for a new one.
    key: Option<i32>,
    on: bool,
}

impl cxx_qt::Initialize for qobject::AlertRule {
    fn initialize(self: Pin<&mut Self>) {
        self.show(&Rule::default());
    }
}

impl qobject::AlertRule {
    fn show(mut self: Pin<&mut Self>, rule: &Rule) {
        let text = |s: &String| QString::from(s.as_str());
        self.as_mut().rust_mut().on = rule.on;
        self.as_mut().set_name(text(&rule.name));
        self.as_mut().set_severity(text(&rule.severity));
        self.as_mut().set_camera(text(&rule.camera));
        self.as_mut().set_label(text(&rule.label));
        self.as_mut().set_zone(text(&rule.zone));
        self.as_mut().set_from(text(&rule.from));
        self.as_mut().set_to(text(&rule.to));
        self.as_mut().set_action(text(&rule.action));
        self.as_mut().set_program(text(&rule.program));
        self.as_mut().set_arguments(text(&rule.args.join("\n")));
        self.as_mut().set_timeout(rule.timeout);
        self.set_every(rule.every);
    }

    fn rule(&self) -> Rule {
        Rule {
            on: self.on,
            name: self.name.to_string().trim().to_owned(),
            severity: self.severity.to_string(),
            camera: self.camera.to_string(),
            label: self.label.to_string(),
            zone: self.zone.to_string(),
            from: self.from.to_string().trim().to_owned(),
            to: self.to.to_string().trim().to_owned(),
            action: self.action.to_string(),
            program: self.program.to_string().trim().to_owned(),
            args: self
                .arguments
                .to_string()
                .lines()
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect(),
            timeout: self.timeout,
            every: self.every,
        }
    }

    pub fn load(mut self: Pin<&mut Self>, rules: &QString, key: i32) {
        let mut rules = actions::parse(&rules.to_string());
        let found = usize::try_from(key).ok().filter(|i| *i < rules.len());
        self.as_mut().rust_mut().key = found.map(|_| key);
        let rule = found.map_or_else(Rule::default, |i| rules.swap_remove(i));
        self.show(&rule);
    }

    pub fn check(self: Pin<&mut Self>) -> bool {
        let problem = self.rule().problem(actions::sandbox()).unwrap_or_default();
        let fine = problem.is_empty();
        self.set_problem(QString::from(problem.as_str()));
        fine
    }

    pub fn saved_in(&self, rules: &QString) -> QString {
        let rule = self.rule();
        let rules = rules.to_string();
        let saved = if let Some(key) = self.key {
            actions::changed(&rules, key, |rules, i| rules[i] = rule)
        } else {
            let mut rules = actions::parse(&rules);
            rules.push(rule);
            actions::to_setting(&rules)
        };
        QString::from(saved.as_str())
    }

    pub fn json(&self) -> QString {
        let text = serde_json::to_string(&self.rule()).unwrap_or_default();
        QString::from(text.as_str())
    }

    pub fn choices(&self, list: &QStringList, current: &QString) -> QStringList {
        let mut all: Vec<String> = list.iter().map(ToString::to_string).collect();
        let current = current.to_string();
        if !current.is_empty() && !all.contains(&current) {
            all.push(current);
        }
        string_list(all)
    }

    pub fn local_path(&self, url: &QString) -> QString {
        QUrl::from(url).to_local_file().unwrap_or_default()
    }
}
