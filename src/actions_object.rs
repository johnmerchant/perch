#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    reason = "cxx-qt generates unsafe FFI glue and takes no attribute on the bridge module"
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
        #[qproperty(bool, active, READ, WRITE = set_active, NOTIFY)]
        #[qproperty(QString, rules, READ, WRITE = set_rules, NOTIFY)]
        #[qproperty(QVariant, rows)]
        #[qproperty(bool, can_run, cxx_name = "canRun")]
        #[qproperty(QString, last)]
        #[qproperty(bool, last_failed, cxx_name = "lastFailed")]
        type AlertActions = super::AlertActionsRust;

        #[cxx_name = "setActive"]
        fn set_active(self: Pin<&mut Self>, active: bool);
        #[cxx_name = "setRules"]
        fn set_rules(self: Pin<&mut Self>, rules: QString);

        #[qinvokable]
        #[cxx_name = "withoutRule"]
        fn without_rule(&self, key: i32) -> QString;
        #[qinvokable]
        #[cxx_name = "withRuleOn"]
        fn with_rule_on(&self, key: i32, on: bool) -> QString;

        #[qinvokable]
        fn test(self: Pin<&mut Self>, rule: &QString);
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, name)]
        #[qproperty(QString, severity)]
        #[qproperty(QString, camera)]
        #[qproperty(QString, label)]
        #[qproperty(QString, zone)]
        #[qproperty(QString, from)]
        #[qproperty(QString, to)]
        #[qproperty(QString, action)]
        #[qproperty(QString, program)]
        #[qproperty(QString, arguments)]
        #[qproperty(i32, timeout)]
        #[qproperty(i32, every)]
        #[qproperty(QString, problem)]
        type AlertRule = super::AlertRuleRust;

        #[qinvokable]
        fn load(self: Pin<&mut Self>, rules: &QString, key: i32);
        #[qinvokable]
        fn check(self: Pin<&mut Self>) -> bool;
        #[qinvokable]
        #[cxx_name = "savedIn"]
        fn saved_in(&self, rules: &QString) -> QString;
        #[qinvokable]
        fn json(&self) -> QString;
        #[qinvokable]
        fn choices(&self, list: &QStringList, current: &QString) -> QStringList;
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
    engine: Option<Arc<Engine>>,
    feed_while_active: Option<feed::Subscription>,
}

impl cxx_qt::Initialize for qobject::AlertActions {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut()
            .set_can_run(actions::sandbox() == Sandbox::None);
        self.set_rows(to_variant(&Value::Array(Vec::new())));
    }
}

fn minute_of_local_day() -> u32 {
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
                    engine.handle(&crate::model::from_value(update), minute_of_local_day());
                }
            })
        });
        self.as_mut().rust_mut().feed_while_active = feed;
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
        let item = actions::made_up_item(&rule, now);
        self.engine().act(rule, item);
    }
}

fn including_current(mut list: Vec<String>, current: String) -> Vec<String> {
    if !current.is_empty() && !list.contains(&current) {
        list.push(current);
    }
    list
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
    loaded_key: Option<i32>,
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
        self.as_mut().set_timeout(rule.timeout_seconds);
        self.set_every(rule.least_seconds_between);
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
            timeout_seconds: self.timeout,
            least_seconds_between: self.every,
        }
    }

    pub fn load(mut self: Pin<&mut Self>, rules: &QString, key: i32) {
        let mut rules = actions::parse(&rules.to_string());
        let found = usize::try_from(key).ok().filter(|i| *i < rules.len());
        self.as_mut().rust_mut().loaded_key = found.map(|_| key);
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
        let saved = if let Some(key) = self.loaded_key {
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
        let list = list.iter().map(ToString::to_string).collect();
        string_list(including_current(list, current.to_string()))
    }

    pub fn local_path(&self, url: &QString) -> QString {
        QUrl::from(url).to_local_file().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::including_current;

    #[test]
    fn a_rules_choice_stays_listed_when_the_server_no_longer_has_it() {
        let list = || vec!["front".to_owned()];
        assert_eq!(including_current(list(), "gone".into()), ["front", "gone"]);
        assert_eq!(including_current(list(), "front".into()), ["front"]);
        assert_eq!(including_current(list(), String::new()), ["front"]);
    }
}
