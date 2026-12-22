//! What Perch gives the desktop's task manager, for QML: `TaskBadge`, the
//! number on its icon (see `taskbar`), and `RecordingPlayer`, the recording
//! open in Perch as a media player (see `recording`).

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module, so the crate's
// `unsafe_code = "deny"` is lifted for this file only.
#![allow(
    unsafe_code,
    clippy::float_cmp,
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
        /// The number on the icon; 0 for none.
        #[qproperty(i32, count)]
        /// The window is shown: its place in the task manager may be new,
        /// so it is told again.
        #[qproperty(bool, window_shown, cxx_name = "windowShown")]
        type TaskBadge = super::TaskBadgeRust;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// It is a media player to other programs; otherwise it costs
        /// nothing.
        #[qproperty(bool, open)]
        #[qproperty(bool, playing)]
        /// What happened, and where and when.
        #[qproperty(QString, title)]
        #[qproperty(QString, subtitle)]
        /// Seconds.
        #[qproperty(f64, position)]
        #[qproperty(f64, length)]
        #[qproperty(f64, rate)]
        /// `skip` goes to the next and previous alert or detection.
        #[qproperty(bool, can_skip, cxx_name = "canSkip")]
        /// What `skip` was asked: the next (1) or previous (-1).
        #[qproperty(i32, direction, READ, NOTIFY = skip)]
        /// What `seek` was asked, in seconds.
        #[qproperty(f64, target, READ, NOTIFY = seek)]
        type RecordingPlayer = super::RecordingPlayerRust;

        /// Asked to play or pause.
        #[qsignal]
        fn play(self: Pin<&mut Self>);
        #[qsignal]
        fn pause(self: Pin<&mut Self>);
        /// Asked for the next or the previous: `direction` says which.
        #[qsignal]
        fn skip(self: Pin<&mut Self>);
        /// Asked for `target` seconds in.
        #[qsignal]
        fn seek(self: Pin<&mut Self>);
        /// Asked to show the window.
        #[qsignal]
        fn raise(self: Pin<&mut Self>);
    }

    impl cxx_qt::Initialize for TaskBadge {}
    impl cxx_qt::Initialize for RecordingPlayer {}
    impl cxx_qt::Threading for RecordingPlayer {}
}

use crate::recording::{self, Ask, Recording};
use crate::taskbar;
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use std::time::Instant;

#[derive(Default)]
pub struct TaskBadgeRust {
    count: i32,
    window_shown: bool,
}

impl cxx_qt::Initialize for qobject::TaskBadge {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut()
            .on_count_changed(|this| taskbar::set_count(*this.count()))
            .release();
        self.on_window_shown_changed(|this| {
            if *this.window_shown() {
                taskbar::repeat();
            }
        })
        .release();
    }
}

#[derive(Default)]
pub struct RecordingPlayerRust {
    open: bool,
    playing: bool,
    title: QString,
    subtitle: QString,
    position: f64,
    length: f64,
    rate: f64,
    can_skip: bool,
    direction: i32,
    target: f64,
    /// Its place among the open recordings, while it has one.
    place: Option<Place>,
}

struct Place(u64);

impl Drop for Place {
    fn drop(&mut self) {
        recording::close(self.0);
    }
}

impl cxx_qt::Initialize for qobject::RecordingPlayer {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().on_open_changed(Self::tell).release();
        self.as_mut().on_playing_changed(Self::tell).release();
        self.as_mut().on_title_changed(Self::tell).release();
        self.as_mut().on_subtitle_changed(Self::tell).release();
        self.as_mut().on_position_changed(Self::tell).release();
        self.as_mut().on_length_changed(Self::tell).release();
        self.as_mut().on_rate_changed(Self::tell).release();
        self.on_can_skip_changed(Self::tell).release();
    }
}

impl qobject::RecordingPlayer {
    fn tell(mut self: Pin<&mut Self>) {
        if !self.open {
            self.as_mut().rust_mut().place = None;
            return;
        }
        let now = Recording {
            title: self.title.to_string(),
            subtitle: self.subtitle.to_string(),
            playing: self.playing,
            rate: self.rate,
            length: self.length,
            position: self.position,
            at: Instant::now(),
            can_skip: self.can_skip,
        };
        if let Some(Place(key)) = self.place {
            recording::update(key, now);
            return;
        }
        let qt_thread = self.qt_thread();
        let ask = move |what: Ask| {
            let _ = qt_thread.queue(move |mut this| match what {
                Ask::Play => this.play(),
                Ask::Pause => this.pause(),
                Ask::Skip(direction) => {
                    this.as_mut().rust_mut().direction = direction;
                    this.skip();
                }
                Ask::Seek(target) => {
                    this.as_mut().rust_mut().target = target;
                    this.seek();
                }
                Ask::Raise => this.raise(),
            });
        };
        self.as_mut().rust_mut().place = Some(Place(recording::open(now, Box::new(ask))));
    }
}
