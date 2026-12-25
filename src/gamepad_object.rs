#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    reason = "cxx-qt needs unsafe extern C++, generates unsafe glue and takes no attribute on its bridge"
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
        #[qproperty(bool, active)]
        #[qproperty(QString, camera)]
        #[qproperty(QString, presets)]
        #[qproperty(bool, invert_pan, cxx_name = "invertPan")]
        #[qproperty(bool, invert_tilt, cxx_name = "invertTilt")]
        #[qproperty(i32, dead_zone, cxx_name = "deadZone")]
        #[qproperty(QString, device)]
        #[qproperty(bool, denied)]
        type GamepadPtz = super::GamepadPtzRust;
    }

    impl cxx_qt::Threading for GamepadPtz {}
    impl cxx_qt::Initialize for GamepadPtz {}
}

use crate::events;
use crate::gamepad::{self, Control, Options, Status};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use std::sync::Arc;
use std::thread::JoinHandle;

struct CameraMover {
    camera: String,
    control: Arc<Control>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for CameraMover {
    fn drop(&mut self) {
        self.control.end();
        if let Some(thread_that_stops_the_camera) = self.thread.take() {
            let _ = thread_that_stops_the_camera.join();
        }
    }
}

#[derive(Default)]
pub struct GamepadPtzRust {
    active: bool,
    camera: QString,
    presets: QString,
    invert_pan: bool,
    invert_tilt: bool,
    dead_zone: i32,
    device: QString,
    denied: bool,
    mover: Option<CameraMover>,
}

impl cxx_qt::Initialize for qobject::GamepadPtz {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().on_active_changed(Self::update).release();
        self.as_mut().on_camera_changed(Self::update).release();
        self.as_mut().on_presets_changed(Self::update).release();
        self.as_mut().on_invert_pan_changed(Self::update).release();
        self.as_mut().on_invert_tilt_changed(Self::update).release();
        self.on_dead_zone_changed(Self::update).release();
    }
}

impl qobject::GamepadPtz {
    fn update(mut self: Pin<&mut Self>) {
        let camera = self.camera().to_string();
        if !*self.active() || camera.is_empty() {
            self.as_mut().rust_mut().mover = None;
            return;
        }
        let options = Options {
            invert_pan: *self.invert_pan(),
            invert_tilt: *self.invert_tilt(),
            dead_zone_percent: *self.dead_zone(),
            presets: self
                .presets()
                .to_string()
                .lines()
                .map(str::to_owned)
                .collect(),
        };
        if let Some(mover) = &self.rust().mover {
            if mover.camera == camera {
                mover.control.set_options(options);
                return;
            }
        }
        self.as_mut().rust_mut().mover = None;
        let mover = self.start(camera, options);
        self.rust_mut().mover = mover;
    }

    fn start(&self, camera: String, options: Options) -> Option<CameraMover> {
        let control = Arc::new(Control::new(options).ok()?);
        let qt_thread = self.qt_thread();
        let topic = format!("{camera}/ptz");
        let thread = std::thread::Builder::new().name("gamepad".into()).spawn({
            let control = Arc::clone(&control);
            move || {
                gamepad::run(
                    &gamepad::root(),
                    &control,
                    |command| events::publish(&topic, command),
                    |status| {
                        let _ = qt_thread.queue(move |this| this.say(&status));
                    },
                );
            }
        });
        match thread {
            Ok(thread) => Some(CameraMover {
                camera,
                control,
                thread: Some(thread),
            }),
            Err(e) => {
                log::error!("no gamepad: could not start its thread: {e}");
                None
            }
        }
    }

    fn say(mut self: Pin<&mut Self>, status: &Status) {
        let device = match status {
            Status::Ready(name) if name.is_empty() => "Gamepad",
            Status::Ready(name) => name,
            _ => "",
        };
        self.as_mut().set_device(QString::from(device));
        self.set_denied(*status == Status::Denied);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    #[test]
    fn letting_go_of_the_camera_waits_until_it_was_told_to_stop() {
        let stopped = Arc::new(AtomicBool::new(false));
        let thread = std::thread::spawn({
            let stopped = Arc::clone(&stopped);
            move || {
                std::thread::sleep(Duration::from_millis(50));
                stopped.store(true, Ordering::SeqCst);
            }
        });
        drop(CameraMover {
            camera: "yard".to_owned(),
            control: Arc::new(Control::new(Options::default()).unwrap()),
            thread: Some(thread),
        });
        assert!(stopped.load(Ordering::SeqCst));
    }
}
