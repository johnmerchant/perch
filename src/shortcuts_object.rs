//! `GlobalShortcuts`: Perch's system-wide shortcuts, for QML (see
//! `shortcuts`). A key pressed comes as a command, the same ones the tray
//! applet and `perch --tray` send.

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
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// Turned on: registered while this is true.
        #[qproperty(bool, active, READ, WRITE = set_active, NOTIFY)]
        /// The cameras, and their names as shown.
        #[qproperty(QStringList, cameras, READ, WRITE = set_cameras, NOTIFY)]
        #[qproperty(QStringList, camera_names, cxx_name = "cameraNames", READ, WRITE = set_camera_names, NOTIFY)]
        /// What the desktop's settings call each camera's action ("%1" is
        /// the camera's name), and the other two.
        #[qproperty(QString, camera_text, cxx_name = "cameraText")]
        #[qproperty(QString, show_text, cxx_name = "showText")]
        #[qproperty(QString, pause_text, cxx_name = "pauseText")]
        /// Who looks after the keys: "plasma", "portal", "none" (this
        /// desktop has no global shortcuts), or "" while off.
        #[qproperty(QString, service)]
        /// The command of the key last pressed, and its argument.
        #[qproperty(QString, command)]
        #[qproperty(QString, argument)]
        /// The token to raise a window with, or "".
        #[qproperty(QString, token)]
        type GlobalShortcuts = super::GlobalShortcutsRust;

        #[cxx_name = "setActive"]
        fn set_active(self: Pin<&mut Self>, value: bool);
        #[cxx_name = "setCameras"]
        fn set_cameras(self: Pin<&mut Self>, value: QStringList);
        #[cxx_name = "setCameraNames"]
        fn set_camera_names(self: Pin<&mut Self>, value: QStringList);

        /// A key was pressed: see `command`.
        #[qsignal]
        fn pressed(self: Pin<&mut Self>);
    }

    impl cxx_qt::Threading for GlobalShortcuts {}
}

use crate::actions;
use crate::shortcuts::{self, Action, Service, Shortcuts, Told};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QStringList};
use std::sync::Mutex;

#[derive(Default)]
pub struct GlobalShortcutsRust {
    active: bool,
    cameras: QStringList,
    camera_names: QStringList,
    camera_text: QString,
    show_text: QString,
    pause_text: QString,
    service: QString,
    command: QString,
    argument: QString,
    token: QString,
}

/// The registration, while on: here so that `stop` reaches it at exit.
static RUNNING: Mutex<Option<Shortcuts>> = Mutex::new(None);

/// Give the keys back, when Perch quits or shortcuts are turned off.
pub fn stop() {
    let running = crate::sync::lock(&RUNNING).take();
    if let Some(running) = running {
        running.stop();
    }
}

impl qobject::GlobalShortcuts {
    fn actions(&self) -> Vec<Action> {
        let text = self.camera_text.to_string();
        let cameras: Vec<(String, String)> = self
            .cameras
            .iter()
            .zip(self.camera_names.iter())
            .map(|(camera, name)| (camera.to_string(), text.replace("%1", &name.to_string())))
            .collect();
        shortcuts::actions(
            &self.show_text.to_string(),
            &self.pause_text.to_string(),
            &cameras,
        )
    }

    pub fn set_active(mut self: Pin<&mut Self>, value: bool) {
        if self.active == value {
            return;
        }
        self.as_mut().rust_mut().active = value;
        self.as_mut().active_changed();
        if !value {
            stop();
            self.set_service(QString::default());
            return;
        }
        // Once the other properties have their values too.
        let qt_thread = self.qt_thread();
        let _ = qt_thread.queue(qobject::GlobalShortcuts::start);
    }

    fn start(mut self: Pin<&mut Self>) {
        let mut running = crate::sync::lock(&RUNNING);
        if !self.active || running.is_some() {
            return;
        }
        let qt_thread = self.qt_thread();
        let tell = move |told| {
            let _ = qt_thread.queue(move |this| this.told(told));
        };
        // Only the portal can be reached from inside a Flatpak or a Snap.
        let sandboxed = actions::sandbox() != actions::Sandbox::None;
        match Shortcuts::start(None, sandboxed, self.actions(), tell) {
            Ok(started) => *running = Some(started),
            Err(e) => {
                log::warn!("global shortcuts: {e}");
                self.as_mut().set_service(QString::from("none"));
            }
        }
    }

    fn told(mut self: Pin<&mut Self>, told: Told) {
        // Turned off since.
        if !self.active {
            return;
        }
        match told {
            Told::Service(service) => self.set_service(QString::from(match service {
                Service::Plasma => "plasma",
                Service::Portal => "portal",
                Service::None => "none",
            })),
            Told::Pressed { id, token } => {
                if let Some((command, argument)) = shortcuts::command(&id) {
                    self.as_mut().set_command(QString::from(command));
                    self.as_mut().set_argument(QString::from(argument));
                    self.as_mut().set_token(QString::from(token.as_str()));
                    self.pressed();
                }
            }
        }
    }

    pub fn set_cameras(mut self: Pin<&mut Self>, value: QStringList) {
        self.as_mut().rust_mut().cameras = value;
        self.as_mut().cameras_changed();
        self.update();
    }

    pub fn set_camera_names(mut self: Pin<&mut Self>, value: QStringList) {
        self.as_mut().rust_mut().camera_names = value;
        self.as_mut().camera_names_changed();
        self.update();
    }

    fn update(self: Pin<&mut Self>) {
        // The two lists follow each other: not while one is ahead.
        if self.cameras.len() != self.camera_names.len() {
            return;
        }
        if let Some(running) = crate::sync::lock(&RUNNING).as_ref() {
            running.set(self.actions());
        }
    }
}
