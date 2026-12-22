//! `GamepadPtz`: moves a PTZ camera with a gamepad while `active`. The
//! device is open, and its thread runs, only then. The reading and the
//! rules are in `gamepad`; its commands go straight to Frigate's event
//! socket, not through QML, so a page going away cannot lose a stop.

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
        /// The camera's page is shown and its window has the focus.
        #[qproperty(bool, active)]
        #[qproperty(QString, camera)]
        /// The camera's presets, for the buttons: one a line.
        #[qproperty(QString, presets)]
        #[qproperty(bool, invert_pan, cxx_name = "invertPan")]
        #[qproperty(bool, invert_tilt, cxx_name = "invertTilt")]
        /// Percent of a stick's travel that does nothing.
        #[qproperty(i32, dead_zone, cxx_name = "deadZone")]
        /// The device in use, or "".
        #[qproperty(QString, device)]
        /// There is one, but this user may not read it.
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

/// The thread reading the device, for one camera. Dropping it stops the
/// camera and lets go of the device.
struct Reader {
    camera: String,
    control: Arc<Control>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.control.end();
        // It is waiting, and ends at once: so the camera has been told to
        // stop by the time the page is gone, or Perch quits.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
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
    reader: Option<Reader>,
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
    /// Start, change or end the reading to match the properties.
    fn update(mut self: Pin<&mut Self>) {
        let camera = self.camera().to_string();
        if !*self.active() || camera.is_empty() {
            self.as_mut().rust_mut().reader = None;
            return;
        }
        let options = Options {
            invert_pan: *self.invert_pan(),
            invert_tilt: *self.invert_tilt(),
            dead_zone: *self.dead_zone(),
            presets: self
                .presets()
                .to_string()
                .lines()
                .map(str::to_owned)
                .collect(),
        };
        if let Some(reader) = &self.rust().reader {
            if reader.camera == camera {
                reader.control.set_options(options);
                return;
            }
        }
        self.as_mut().rust_mut().reader = None;
        let reader = self.start(camera, options);
        self.rust_mut().reader = reader;
    }

    fn start(&self, camera: String, options: Options) -> Option<Reader> {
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
            Ok(thread) => Some(Reader {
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
