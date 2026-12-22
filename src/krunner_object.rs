//! `KRunnerResults`: Perch's results in KRunner (see `krunner`), on while
//! `enabled`. QML gives it what Perch knows and does what is chosen.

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
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// Off, it has no thread and no place on the bus.
        #[qproperty(bool, enabled)]
        /// The cameras, the names they are shown with, and the labels
        /// Frigate tracks.
        #[qproperty(QStringList, cameras)]
        #[qproperty(QStringList, titles)]
        #[qproperty(QStringList, labels)]
        /// The locale's short formats.
        #[qproperty(QString, time_format, cxx_name = "timeFormat")]
        #[qproperty(QString, date_format, cxx_name = "dateFormat")]
        /// What was chosen: a command of the app's (`instance::COMMANDS`),
        /// its argument, and the token that lets the window come forward.
        #[qproperty(QString, command, READ, NOTIFY = chosen)]
        #[qproperty(QString, argument, READ, NOTIFY = chosen)]
        #[qproperty(QString, token, READ, NOTIFY = chosen)]
        type KRunnerResults = super::KRunnerResultsRust;

        /// A result was chosen in KRunner.
        #[qsignal]
        fn chosen(self: Pin<&mut Self>);
    }

    impl cxx_qt::Threading for KRunnerResults {}
    impl cxx_qt::Initialize for KRunnerResults {}
}

use crate::krunner::Runner;
use crate::krunner_query::Known;
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QStringList};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct KRunnerResultsRust {
    enabled: bool,
    cameras: QStringList,
    titles: QStringList,
    labels: QStringList,
    time_format: QString,
    date_format: QString,
    command: QString,
    argument: QString,
    token: QString,
    known: Arc<Mutex<Known>>,
    runner: Option<Runner>,
}

impl cxx_qt::Initialize for qobject::KRunnerResults {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().on_enabled_changed(Self::switch).release();
        self.as_mut().on_cameras_changed(Self::learn).release();
        self.as_mut().on_titles_changed(Self::learn).release();
        self.as_mut().on_labels_changed(Self::learn).release();
        self.as_mut().on_time_format_changed(Self::learn).release();
        self.on_date_format_changed(Self::learn).release();
    }
}

impl qobject::KRunnerResults {
    fn switch(mut self: Pin<&mut Self>) {
        if !*self.enabled() {
            self.as_mut().rust_mut().runner = None;
            return;
        }
        // A Snap has no place on the session bus.
        if self.rust().runner.is_some() || std::env::var_os("SNAP").is_some() {
            return;
        }
        let qt_thread = self.qt_thread();
        let chosen = move |command: &'static str, argument: String, token: String| {
            let _ = qt_thread.queue(move |mut this| {
                {
                    let mut r = this.as_mut().rust_mut();
                    r.command = QString::from(command);
                    r.argument = QString::from(argument.as_str());
                    r.token = QString::from(token.as_str());
                }
                this.chosen();
            });
        };
        match Runner::start(self.rust().known.clone(), Box::new(chosen)) {
            Ok(runner) => self.as_mut().rust_mut().runner = Some(runner),
            Err(e) => log::warn!("no results in KRunner: {e}"),
        }
    }

    fn learn(self: Pin<&mut Self>) {
        let r = self.rust();
        let texts = |list: &QStringList| list.iter().map(ToString::to_string).collect::<Vec<_>>();
        *crate::sync::lock(&r.known) = Known {
            cameras: texts(&r.cameras)
                .into_iter()
                .zip(texts(&r.titles))
                .collect(),
            labels: texts(&r.labels),
            time_format: r.time_format.to_string(),
            date_format: r.date_format.to_string(),
        };
    }
}
