#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    reason = "cxx-qt's bridge generates unsafe glue and takes no attribute on its module"
)]

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, available)]
        type UpdateCheck = super::UpdateCheckRust;

        #[qinvokable]
        fn check(self: Pin<&mut Self>);

        #[qinvokable]
        fn packaged(&self) -> bool;

        #[qinvokable]
        fn page(&self) -> QString;
    }

    impl cxx_qt::Threading for UpdateCheck {}
}

use crate::update;
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use std::time::{Duration, SystemTime};

const ASK_AGAIN_AFTER: Duration = Duration::from_hours(24);

#[derive(Default)]
pub struct UpdateCheckRust {
    available: QString,
    asking: bool,
    answered_by_wall_clock: Option<SystemTime>,
}

impl qobject::UpdateCheck {
    pub fn check(mut self: Pin<&mut Self>) {
        let recent = self
            .answered_by_wall_clock
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|ago| ago < ASK_AGAIN_AFTER);
        if self.asking || recent {
            return;
        }
        let Some(url) = update::source() else {
            return;
        };
        self.as_mut().rust_mut().asking = true;
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let answer = update::newer_release(&url).map_err(|e| e.to_string());
            let _ = qt_thread.queue(move |mut this| {
                this.as_mut().rust_mut().asking = false;
                match answer {
                    Ok(newer) => {
                        this.as_mut().rust_mut().answered_by_wall_clock = Some(SystemTime::now());
                        this.set_available(QString::from(&newer.unwrap_or_default()));
                    }
                    Err(likely_offline) => {
                        log::debug!("could not look for a newer Perch: {likely_offline}");
                    }
                }
            });
        });
    }

    pub fn packaged(&self) -> bool {
        update::packaged()
    }

    pub fn page(&self) -> QString {
        QString::from(&update::whats_new_page(&self.available.to_string()))
    }
}
