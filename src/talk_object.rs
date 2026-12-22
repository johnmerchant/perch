//! `CameraTalk`: speaking through a camera while `held`. It asks go2rtc
//! whether the camera takes sound, connects when the button is pressed,
//! opens the microphone only once connected, and closes it the moment the
//! button is let go. The rest is in `talk` and `microphone`.

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module, so the crate's
// `unsafe_code = "deny"` is lifted for this file only. The generated code
// also boxes the Rust struct.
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
        /// The camera's go2rtc streams, one a line: the first that takes
        /// sound is spoken through.
        #[qproperty(QString, streams)]
        /// One of them does.
        #[qproperty(bool, available)]
        /// The button is held (and its page and window are in front).
        #[qproperty(bool, held)]
        /// Connecting; the microphone is still closed.
        #[qproperty(bool, connecting)]
        /// The microphone is open and the camera is sounding it.
        #[qproperty(bool, on_air, cxx_name = "onAir")]
        /// Why the last talk ended, when not by letting go: "", "long",
        /// "refused", "unreachable" or "failed" ...
        #[qproperty(QString, problem)]
        /// ... and in whose words, if any.
        #[qproperty(QString, detail)]
        /// `PERCH_TALK_TONE` is set: a test may hold the button.
        #[qproperty(bool, testing)]
        type CameraTalk = super::CameraTalkRust;
    }

    impl cxx_qt::Threading for CameraTalk {}
    impl cxx_qt::Initialize for CameraTalk {}
}

use crate::microphone::Microphone;
use crate::proxy::percent_encode;
use crate::session;
use crate::talk::{self, Accepts, Control, Ended};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use std::sync::Arc;

/// A talk under way. Dropping it closes the microphone, then ends the
/// thread.
struct Talking {
    control: Arc<Control>,
    microphone: Option<Microphone>,
}

impl Drop for Talking {
    fn drop(&mut self) {
        self.microphone = None;
        self.control.end();
    }
}

#[derive(Default)]
pub struct CameraTalkRust {
    streams: QString,
    available: bool,
    held: bool,
    connecting: bool,
    on_air: bool,
    problem: QString,
    detail: QString,
    testing: bool,
    /// Send a tone; no microphone will open.
    tone: bool,
    /// The stream to speak through, and what it takes.
    through: Option<(String, Accepts)>,
    talking: Option<Talking>,
    /// Counts `streams` asked about, and talks: an answer to an older one
    /// is ignored.
    asked: u32,
    talks: u32,
}

/// The test hook `PERCH_TALK_TONE`: whether it is set, and so whether to
/// send a tone in place of the microphone. (With "microphone", the button
/// can be held but the microphone is used: for a stand-in sound server.)
fn testing() -> (bool, bool) {
    let value = std::env::var("PERCH_TALK_TONE").unwrap_or_default();
    (
        !value.is_empty(),
        !value.is_empty() && value != "microphone",
    )
}

/// The first of `streams` that takes sound Perch can send.
fn find(streams: &[String]) -> Option<(String, Accepts)> {
    let session = session::current()?;
    streams.iter().find_map(|stream| {
        let path = format!("/api/go2rtc/streams/{}", percent_encode(stream));
        let answer = session.send("GET", &path, None, &[]).ok()?;
        if !answer.status().is_success() {
            return None;
        }
        let text = answer.into_body().read_to_string().ok()?;
        let accepts = talk::accepts(&serde_json::from_str(&text).ok()?)?;
        Some((stream.clone(), accepts))
    })
}

impl cxx_qt::Initialize for qobject::CameraTalk {
    fn initialize(mut self: Pin<&mut Self>) {
        let (testing, tone) = testing();
        self.as_mut().set_testing(testing);
        self.as_mut().rust_mut().tone = tone;
        self.as_mut().on_streams_changed(Self::ask).release();
        self.on_held_changed(|this| {
            if *this.held() {
                this.start();
            } else {
                this.stop();
            }
        })
        .release();
    }
}

impl qobject::CameraTalk {
    /// Ask go2rtc which stream takes sound. It looks at the camera to
    /// answer, so ask once, and off the Qt thread.
    fn ask(mut self: Pin<&mut Self>) {
        self.as_mut().stop();
        self.as_mut().set_available(false);
        let mut r = self.as_mut().rust_mut();
        r.through = None;
        r.asked = r.asked.wrapping_add(1);
        let asked = r.asked;
        let streams: Vec<String> = self
            .streams()
            .to_string()
            .lines()
            .map(str::to_owned)
            .collect();
        if streams.is_empty() {
            return;
        }
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let found = find(&streams);
            let _ = qt_thread.queue(move |mut this| {
                if this.rust().asked == asked {
                    let takes_sound = found.is_some();
                    this.as_mut().rust_mut().through = found;
                    // Last: the button may be held the moment it appears.
                    this.set_available(takes_sound);
                }
            });
        });
    }

    fn start(mut self: Pin<&mut Self>) {
        self.as_mut().stop();
        self.as_mut().set_problem(QString::default());
        self.as_mut().set_detail(QString::default());
        let (Some((stream, accepts)), Some(session)) =
            (self.rust().through.clone(), session::current())
        else {
            return;
        };
        let Ok(control) = Control::new() else {
            return;
        };
        let control = Arc::new(control);
        let mut r = self.as_mut().rust_mut();
        r.talks = r.talks.wrapping_add(1);
        let this_talk = r.talks;
        r.talking = Some(Talking {
            control: Arc::clone(&control),
            microphone: None,
        });
        self.as_mut().set_connecting(true);
        let tone = self.rust().tone;
        let qt_thread = self.qt_thread();
        let spawned = std::thread::Builder::new()
            .name("talk".into())
            .spawn(move || {
                let ended = talk::run(&session, &stream, accepts, &control, tone, || {
                    let _ = qt_thread.queue(move |this| {
                        if this.rust().talks == this_talk {
                            this.go_on_air();
                        }
                    });
                });
                let _ = qt_thread.queue(move |this| {
                    if this.rust().talks == this_talk {
                        this.ended(&ended);
                    }
                });
            });
        if let Err(e) = spawned {
            self.ended(&Ended::Failed(e.to_string()));
        }
    }

    /// Connected: only now open the microphone, if the button is still
    /// held.
    fn go_on_air(mut self: Pin<&mut Self>) {
        let Some(control) = self.rust().talking.as_ref().map(|t| Arc::clone(&t.control)) else {
            return;
        };
        if !self.rust().tone {
            let Some(microphone) = Microphone::open(move |samples| control.hear(samples)) else {
                self.ended(&Ended::Failed(
                    "the microphone could not be opened".to_owned(),
                ));
                return;
            };
            if let Some(talking) = &mut self.as_mut().rust_mut().talking {
                talking.microphone = Some(microphone);
            }
        }
        self.as_mut().set_connecting(false);
        self.set_on_air(true);
    }

    fn ended(mut self: Pin<&mut Self>, why: &Ended) {
        let (problem, detail) = match why {
            Ended::Released => ("", ""),
            Ended::TooLong => ("long", ""),
            Ended::Unreachable => ("unreachable", ""),
            Ended::Refused(e) => ("refused", e.as_str()),
            Ended::Failed(e) => ("failed", e.as_str()),
        };
        if !problem.is_empty() {
            log::warn!("two-way talk: {why:?}");
        }
        self.as_mut().set_detail(QString::from(detail));
        self.as_mut().set_problem(QString::from(problem));
        self.stop();
    }

    fn stop(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().talking = None;
        self.as_mut().set_connecting(false);
        self.set_on_air(false);
    }
}
