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
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, streams)]
        #[qproperty(bool, available)]
        #[qproperty(bool, held)]
        #[qproperty(bool, connecting)]
        #[qproperty(bool, on_air, cxx_name = "onAir")]
        #[qproperty(QString, problem)]
        #[qproperty(QString, detail)]
        #[qproperty(bool, testing)]
        type CameraTalk = super::CameraTalkRust;
    }

    impl cxx_qt::Threading for CameraTalk {}
    impl cxx_qt::Initialize for CameraTalk {}
}

use crate::microphone::OpenMicrophone;
use crate::proxy::percent_encode;
use crate::session;
use crate::talk::{self, Accepts, Control, Ended};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use std::sync::Arc;

struct Talking {
    control: Arc<Control>,
    microphone: Option<OpenMicrophone>,
}

impl Talking {
    fn close_microphone(&mut self) {
        self.microphone = None;
    }
}

impl Drop for Talking {
    fn drop(&mut self) {
        self.close_microphone();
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
    tone_and_no_microphone: bool,
    stream_taking_sound: Option<(String, Accepts)>,
    talking: Option<Talking>,
    latest_ask: u32,
    latest_talk: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum TestHook {
    Unset,
    HoldWithRealMicrophone,
    ToneAndNoMicrophone,
}

impl TestHook {
    fn from_value(perch_talk_tone: &str) -> Self {
        match perch_talk_tone {
            "" => Self::Unset,
            "microphone" => Self::HoldWithRealMicrophone,
            _ => Self::ToneAndNoMicrophone,
        }
    }
}

fn first_taking_sound(streams: &[String]) -> Option<(String, Accepts)> {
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
        let hook = TestHook::from_value(&std::env::var("PERCH_TALK_TONE").unwrap_or_default());
        self.as_mut().set_testing(hook != TestHook::Unset);
        self.as_mut().rust_mut().tone_and_no_microphone = hook == TestHook::ToneAndNoMicrophone;
        self.as_mut()
            .on_streams_changed(Self::ask_go2rtc_off_the_qt_thread)
            .release();
        self.on_held_changed(|this| {
            if *this.held() {
                this.start();
            } else {
                this.close_microphone_and_hang_up();
            }
        })
        .release();
    }
}

impl qobject::CameraTalk {
    fn ask_go2rtc_off_the_qt_thread(mut self: Pin<&mut Self>) {
        self.as_mut().close_microphone_and_hang_up();
        self.as_mut().set_available(false);
        let mut r = self.as_mut().rust_mut();
        r.stream_taking_sound = None;
        r.latest_ask = r.latest_ask.wrapping_add(1);
        let latest_ask = r.latest_ask;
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
            let found = first_taking_sound(&streams);
            let _ = qt_thread.queue(move |this| {
                if this.rust().latest_ask == latest_ask {
                    this.set_stream_then_let_it_be_held(found);
                }
            });
        });
    }

    fn set_stream_then_let_it_be_held(mut self: Pin<&mut Self>, found: Option<(String, Accepts)>) {
        let takes_sound = found.is_some();
        self.as_mut().rust_mut().stream_taking_sound = found;
        self.set_available(takes_sound);
    }

    fn start(mut self: Pin<&mut Self>) {
        self.as_mut().close_microphone_and_hang_up();
        self.as_mut().set_problem(QString::default());
        self.as_mut().set_detail(QString::default());
        let (Some((stream, accepts)), Some(session)) =
            (self.rust().stream_taking_sound.clone(), session::current())
        else {
            return;
        };
        let Ok(control) = Control::new() else {
            return;
        };
        let control = Arc::new(control);
        let mut r = self.as_mut().rust_mut();
        r.latest_talk = r.latest_talk.wrapping_add(1);
        let this_talk = r.latest_talk;
        r.talking = Some(Talking {
            control: Arc::clone(&control),
            microphone: None,
        });
        self.as_mut().set_connecting(true);
        let tone = self.rust().tone_and_no_microphone;
        let qt_thread = self.qt_thread();
        let spawned = std::thread::Builder::new()
            .name("talk".into())
            .spawn(move || {
                let ended = talk::run(&session, &stream, accepts, &control, tone, || {
                    let _ = qt_thread.queue(move |this| {
                        if this.rust().latest_talk == this_talk {
                            this.open_microphone_if_still_held();
                        }
                    });
                });
                let _ = qt_thread.queue(move |this| {
                    if this.rust().latest_talk == this_talk {
                        this.ended(&ended);
                    }
                });
            });
        if let Err(e) = spawned {
            self.ended(&Ended::Failed(e.to_string()));
        }
    }

    fn open_microphone_if_still_held(mut self: Pin<&mut Self>) {
        let Some(control) = self.rust().talking.as_ref().map(|t| Arc::clone(&t.control)) else {
            return;
        };
        if !self.rust().tone_and_no_microphone {
            let Some(microphone) =
                OpenMicrophone::open_on_qt_thread(move |samples| control.hear(samples))
            else {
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
            Ended::WebrtcPortUnreachable => ("unreachable", ""),
            Ended::Refused(e) => ("refused", e.as_str()),
            Ended::Failed(e) => ("failed", e.as_str()),
        };
        if !problem.is_empty() {
            log::warn!("two-way talk: {why:?}");
        }
        self.as_mut().set_detail(QString::from(detail));
        self.as_mut().set_problem(QString::from(problem));
        self.close_microphone_and_hang_up();
    }

    fn close_microphone_and_hang_up(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().talking = None;
        self.as_mut().set_connecting(false);
        self.set_on_air(false);
    }
}

#[cfg(test)]
mod tests {
    use super::TestHook;

    #[test]
    fn only_a_test_may_hold_the_button_and_a_tone_opens_no_microphone() {
        assert_eq!(TestHook::from_value(""), TestHook::Unset);
        assert_eq!(TestHook::from_value("1"), TestHook::ToneAndNoMicrophone);
        assert_eq!(
            TestHook::from_value("microphone"),
            TestHook::HoldWithRealMicrophone
        );
    }
}
