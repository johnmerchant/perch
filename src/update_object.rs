//! `UpdateCheck`: the newer Perch there is, if any (see `update`).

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
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// The newer version, or "".
        #[qproperty(QString, available)]
        type UpdateCheck = super::UpdateCheckRust;

        /// Ask, unless GitHub answered within the last day or this copy
        /// came in a package.
        #[qinvokable]
        fn check(self: Pin<&mut Self>);

        /// Whether this copy came in a package.
        #[qinvokable]
        fn packaged(&self) -> bool;

        /// The page that says what is new in it.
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

const EVERY: Duration = Duration::from_hours(24);

#[derive(Default)]
pub struct UpdateCheckRust {
    available: QString,
    asking: bool,
    /// By the wall clock, which goes on while the computer sleeps.
    answered: Option<SystemTime>,
}

impl qobject::UpdateCheck {
    pub fn check(mut self: Pin<&mut Self>) {
        let recent = self
            .answered
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|ago| ago < EVERY);
        if self.asking || recent {
            return;
        }
        let Some(url) = update::source() else {
            return;
        };
        self.as_mut().rust_mut().asking = true;
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let answer = update::check(&url).map_err(|e| e.to_string());
            let _ = qt_thread.queue(move |mut this| {
                this.as_mut().rust_mut().asking = false;
                match answer {
                    Ok(newer) => {
                        this.as_mut().rust_mut().answered = Some(SystemTime::now());
                        this.set_available(QString::from(&newer.unwrap_or_default()));
                    }
                    // Offline, most likely: the next hour asks again.
                    Err(e) => log::debug!("could not look for a newer Perch: {e}"),
                }
            });
        });
    }

    pub fn packaged(&self) -> bool {
        update::packaged()
    }

    pub fn page(&self) -> QString {
        QString::from(&update::page(&self.available.to_string()))
    }
}
