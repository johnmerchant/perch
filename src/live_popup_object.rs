//! `LivePopup`: the live pop-up on detection, for QML: which camera its
//! window shows, if any (rules in `live_popup`). It hears Frigate's tracked
//! objects straight from the event socket's handler, and only while it is
//! on: off, each message costs one look at an empty `LISTENER`.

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
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// Open by itself when something comes into view: turned on,
        /// connected and not paused.
        #[qproperty(bool, watching, READ, WRITE = set_watching, NOTIFY)]
        /// Connected to Frigate: the window closes when it is not.
        #[qproperty(bool, connected, READ, WRITE = set_connected, NOTIFY)]
        /// Cameras left out, and the kinds of object to open for: both
        /// comma-separated, as the settings keep them.
        #[qproperty(QString, cameras_off, cxx_name = "camerasOff")]
        #[qproperty(QString, labels)]
        /// Seconds to stay after the last object left, and at most.
        #[qproperty(i32, linger)]
        #[qproperty(i32, longest)]
        /// The camera to show, or "" for no window.
        #[qproperty(QString, camera)]
        /// What came into view there; "" when the user opened it.
        #[qproperty(QString, label)]
        /// Its alert, once Frigate has made one: the review item's id and
        /// the notification's title, or "".
        #[qproperty(QString, alert)]
        #[qproperty(QString, alert_title, cxx_name = "alertTitle")]
        /// Show alerts in the window instead of notifying about them.
        #[qproperty(bool, instead)]
        /// The window's video plays where the user sees it; the window says.
        #[qproperty(bool, playing, READ, WRITE = set_playing, NOTIFY)]
        /// The review item `notify` and `taken` are about.
        #[qproperty(QString, offered)]
        /// Call `tick` every second while this is true.
        #[qproperty(bool, ticking)]
        type LivePopup = super::LivePopupRust;

        #[cxx_name = "setWatching"]
        fn set_watching(self: Pin<&mut Self>, value: bool);
        #[cxx_name = "setConnected"]
        fn set_connected(self: Pin<&mut Self>, value: bool);

        #[qinvokable]
        fn tick(self: Pin<&mut Self>);

        /// Closed by the user: it stays closed for what is in view now.
        #[qinvokable]
        fn close(self: Pin<&mut Self>);

        /// Show `camera` until closed, or close it if it is shown.
        #[qinvokable]
        fn toggle(self: Pin<&mut Self>, camera: &QString);

        /// Frigate made a review item, to be notified about under `title`.
        /// Answers with `notify` or `taken`, at once or within seconds.
        #[qinvokable]
        fn offer(self: Pin<&mut Self>, item: &QVariant, title: &QString);
        /// Send the notification.
        #[qsignal]
        fn notify(self: Pin<&mut Self>);
        /// The window shows it instead.
        #[qsignal]
        fn taken(self: Pin<&mut Self>);

        #[cxx_name = "setPlaying"]
        fn set_playing(self: Pin<&mut Self>, value: bool);

        /// This Wayland desktop is known to keep layer surfaces on top.
        #[qinvokable]
        #[cxx_name = "keepsOnTop"]
        fn keeps_on_top(self: &Self) -> bool;
    }

    impl cxx_qt::Threading for LivePopup {}
}

use crate::{frigate, live_popup};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QVariant};
use live_popup::{Alert, Limits, Popup};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct LivePopupRust {
    watching: bool,
    connected: bool,
    cameras_off: QString,
    labels: QString,
    linger: i32,
    longest: i32,
    camera: QString,
    label: QString,
    ticking: bool,
    alert: QString,
    alert_title: QString,
    instead: bool,
    playing: bool,
    offered: QString,
    popup: Popup,
    /// Alerts the window has, until its video plays: when each was offered.
    waiting: Vec<(String, Instant)>,
}

/// How long the window's video may take to start before an alert is
/// notified about after all.
const PATIENCE: Duration = Duration::from_secs(4);

/// The pop-up, while it watches.
static LISTENER: Mutex<Option<cxx_qt::CxxQtThread<qobject::LivePopup>>> = Mutex::new(None);

/// One of Frigate's `events` messages came.
pub fn heard(payload: &str) {
    if let Some(qt_thread) = crate::sync::lock(&LISTENER).as_ref() {
        if let Some(tracked) = live_popup::parse(payload) {
            let _ = qt_thread.queue(move |this| this.tracked(tracked));
        }
    }
}

impl qobject::LivePopup {
    fn limits(&self) -> Limits {
        let seconds = |s: i32| Duration::from_secs(u64::try_from(s).unwrap_or(0));
        Limits {
            linger: seconds(self.linger),
            longest: seconds(self.longest),
        }
    }

    fn tracked(mut self: Pin<&mut Self>, tracked: live_popup::Tracked) {
        // Turned off since the message came.
        if !self.watching {
            return;
        }
        let listed = |list: &QString, item: &str| {
            frigate::muted(&list.to_string()).iter().any(|i| i == item)
        };
        let wanted =
            !listed(&self.cameras_off, &tracked.camera) && listed(&self.labels, &tracked.label);
        let limits = self.limits();
        self.as_mut()
            .rust_mut()
            .popup
            .tracked(tracked, wanted, limits, Instant::now());
        self.publish();
    }

    pub fn set_watching(mut self: Pin<&mut Self>, value: bool) {
        if self.watching == value {
            return;
        }
        *crate::sync::lock(&LISTENER) = value.then(|| self.qt_thread());
        self.as_mut().rust_mut().watching = value;
        self.as_mut().rust_mut().popup.forget();
        self.as_mut().watching_changed();
        self.publish();
    }

    pub fn set_connected(mut self: Pin<&mut Self>, value: bool) {
        if self.connected == value {
            return;
        }
        self.as_mut().rust_mut().connected = value;
        self.as_mut().connected_changed();
        if !value {
            self.as_mut().rust_mut().popup.unpin();
            self.publish();
        }
    }

    pub fn tick(mut self: Pin<&mut Self>) {
        let limits = self.limits();
        self.as_mut().rust_mut().popup.tick(limits, Instant::now());
        self.publish();
    }

    pub fn close(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().popup.close(Instant::now());
        self.publish();
    }

    pub fn toggle(mut self: Pin<&mut Self>, camera: &QString) {
        if !self.connected {
            return;
        }
        self.as_mut()
            .rust_mut()
            .popup
            .toggle(&camera.to_string(), Instant::now());
        self.publish();
    }

    fn publish(mut self: Pin<&mut Self>) {
        let (camera, label) = self.popup.showing().unwrap_or(("", ""));
        let (camera, label) = (QString::from(camera), QString::from(label));
        let ticking = self.popup.ticking();
        let alert = self.popup.alert().cloned().unwrap_or_default();
        // Another camera's video has yet to start.
        if camera != self.camera {
            self.as_mut().rust_mut().playing = false;
            self.as_mut().playing_changed();
        }
        // The setters leave unchanged values alone.
        self.as_mut().set_alert(QString::from(alert.id.as_str()));
        self.as_mut()
            .set_alert_title(QString::from(alert.title.as_str()));
        self.as_mut().set_label(label);
        self.as_mut().set_camera(camera);
        self.as_mut().set_ticking(ticking);
        self.settle();
    }

    pub fn offer(mut self: Pin<&mut Self>, item: &QVariant, title: &QString) {
        let item = crate::variant::from_variant(item);
        let id = item["id"].as_str().unwrap_or_default();
        let objects: Vec<&str> = item["data"]["detections"]
            .as_array()
            .map(|a| a.iter().filter_map(serde_json::Value::as_str).collect())
            .unwrap_or_default();
        let alert = Alert {
            id: id.to_owned(),
            title: title.to_string(),
        };
        let camera = item["camera"].as_str().unwrap_or_default();
        let shown = self
            .as_mut()
            .rust_mut()
            .popup
            .offer(alert, camera, &objects);
        if shown && self.instead {
            // Offered before, as a detection: this is the same one.
            let mut this = self.as_mut().rust_mut();
            this.waiting.retain(|(other, _)| other != id);
            this.waiting.push((id.to_owned(), Instant::now()));
        } else {
            self.as_mut().set_offered(QString::from(id));
            self.as_mut().notify();
        }
        self.publish();
    }

    pub fn set_playing(mut self: Pin<&mut Self>, value: bool) {
        if self.playing == value {
            return;
        }
        self.as_mut().rust_mut().playing = value;
        self.as_mut().playing_changed();
        self.settle();
    }

    /// Decide about the waiting alerts: the window has one once its video
    /// plays, and anything else that happens first sends the notification.
    fn settle(mut self: Pin<&mut Self>) {
        let now = Instant::now();
        let current = self.popup.alert().map(|a| a.id.clone());
        let playing = self.playing;
        let mut decided = Vec::new();
        self.as_mut().rust_mut().waiting.retain(|(id, since)| {
            let shown = current.as_ref() == Some(id);
            let wait = shown && !playing && now.saturating_duration_since(*since) < PATIENCE;
            if !wait {
                decided.push((id.clone(), shown && playing));
            }
            wait
        });
        for (id, shown) in decided {
            self.as_mut().set_offered(QString::from(id.as_str()));
            if shown {
                self.as_mut().taken();
            } else {
                self.as_mut().notify();
            }
        }
    }

    pub fn keeps_on_top(&self) -> bool {
        std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| live_popup::keeps_on_top(&d))
    }
}
