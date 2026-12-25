#![allow(
    unsafe_code,
    clippy::float_cmp,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    reason = "cxx-qt's bridge needs unsafe extern C++ and takes no attribute itself"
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
        #[qproperty(i32, count)]
        #[qproperty(bool, window_shown, cxx_name = "windowShown")]
        type TaskBadge = super::TaskBadgeRust;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(bool, open)]
        #[qproperty(bool, playing)]
        #[qproperty(QString, title)]
        #[qproperty(QString, subtitle)]
        #[qproperty(f64, position)]
        #[qproperty(f64, length)]
        #[qproperty(f64, rate)]
        #[qproperty(bool, can_skip, cxx_name = "canSkip")]
        #[qproperty(i32, direction, READ, NOTIFY = skip)]
        #[qproperty(f64, target, READ, NOTIFY = seek)]
        type RecordingPlayer = super::RecordingPlayerRust;

        #[qsignal]
        fn play(self: Pin<&mut Self>);
        #[qsignal]
        fn pause(self: Pin<&mut Self>);
        #[qsignal]
        fn skip(self: Pin<&mut Self>);
        #[qsignal]
        fn seek(self: Pin<&mut Self>);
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
                taskbar::repeat_for_new_task_manager();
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
    closed_on_drop: Option<OpenRecording>,
}

struct OpenRecording(u64);

impl Drop for OpenRecording {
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
            self.as_mut().rust_mut().closed_on_drop = None;
            return;
        }
        let now = Recording {
            title: self.title.to_string(),
            subtitle: self.subtitle.to_string(),
            playing: self.playing,
            rate: self.rate,
            length_seconds: self.length,
            position_seconds: self.position,
            position_taken_at: Instant::now(),
            can_skip: self.can_skip,
        };
        if let Some(OpenRecording(key)) = self.closed_on_drop {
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
                Ask::SeekToSeconds(target) => {
                    this.as_mut().rust_mut().target = target;
                    this.seek();
                }
                Ask::Raise => this.raise(),
            });
        };
        self.as_mut().rust_mut().closed_on_drop =
            Some(OpenRecording(recording::open(now, Box::new(ask))));
    }
}
