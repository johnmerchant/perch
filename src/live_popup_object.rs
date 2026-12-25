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
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(bool, watching, READ, WRITE = set_watching, NOTIFY)]
        #[qproperty(bool, connected, READ, WRITE = set_connected, NOTIFY)]
        #[qproperty(QString, cameras_off, cxx_name = "camerasOff")]
        #[qproperty(QString, labels)]
        #[qproperty(i32, linger)]
        #[qproperty(i32, longest)]
        #[qproperty(QString, camera)]
        #[qproperty(QString, label)]
        #[qproperty(QString, alert)]
        #[qproperty(QString, alert_title, cxx_name = "alertTitle")]
        #[qproperty(bool, instead)]
        #[qproperty(bool, playing, READ, WRITE = set_playing, NOTIFY)]
        #[qproperty(QString, offered)]
        #[qproperty(bool, ticking)]
        type LivePopup = super::LivePopupRust;

        #[cxx_name = "setWatching"]
        fn set_watching(self: Pin<&mut Self>, value: bool);
        #[cxx_name = "setConnected"]
        fn set_connected(self: Pin<&mut Self>, value: bool);

        #[qinvokable]
        fn tick(self: Pin<&mut Self>);

        #[qinvokable]
        fn close(self: Pin<&mut Self>);

        #[qinvokable]
        fn toggle(self: Pin<&mut Self>, camera: &QString);

        #[qinvokable]
        fn offer(self: Pin<&mut Self>, item: &QVariant, title: &QString);
        #[qsignal]
        fn notify(self: Pin<&mut Self>);
        #[qsignal]
        fn taken(self: Pin<&mut Self>);

        #[cxx_name = "setPlaying"]
        fn set_playing(self: Pin<&mut Self>, value: bool);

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
    alerts_awaiting_video: Vec<(String, Instant)>,
}

const NOTIFY_IF_NO_VIDEO_AFTER: Duration = Duration::from_secs(4);

static POPUP_WHILE_WATCHING: Mutex<Option<cxx_qt::CxxQtThread<qobject::LivePopup>>> =
    Mutex::new(None);

pub fn heard(payload: &str) {
    if let Some(qt_thread) = crate::sync::lock(&POPUP_WHILE_WATCHING).as_ref() {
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
        let turned_off_since_it_was_sent = !self.watching;
        if turned_off_since_it_was_sent {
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
        *crate::sync::lock(&POPUP_WHILE_WATCHING) = value.then(|| self.qt_thread());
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
        let video_has_yet_to_start = camera != self.camera;
        if video_has_yet_to_start {
            self.as_mut().rust_mut().playing = false;
            self.as_mut().playing_changed();
        }
        self.as_mut()
            .set_alert(QString::from(alert.review_id.as_str()));
        self.as_mut()
            .set_alert_title(QString::from(alert.title.as_str()));
        self.as_mut().set_label(label);
        self.as_mut().set_camera(camera);
        self.as_mut().set_ticking(ticking);
        self.settle_alerts_awaiting_video();
    }

    pub fn offer(mut self: Pin<&mut Self>, item: &QVariant, title: &QString) {
        let item = crate::variant::from_variant(item);
        let id = item["id"].as_str().unwrap_or_default();
        let objects: Vec<&str> = item["data"]["detections"]
            .as_array()
            .map(|a| a.iter().filter_map(serde_json::Value::as_str).collect())
            .unwrap_or_default();
        let alert = Alert {
            review_id: id.to_owned(),
            title: title.to_string(),
        };
        let camera = item["camera"].as_str().unwrap_or_default();
        let shown = self
            .as_mut()
            .rust_mut()
            .popup
            .offer(alert, camera, &objects);
        if shown && self.instead {
            let mut this = self.as_mut().rust_mut();
            this.alerts_awaiting_video
                .retain(|(offered_before, _)| offered_before != id);
            this.alerts_awaiting_video
                .push((id.to_owned(), Instant::now()));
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
        self.settle_alerts_awaiting_video();
    }

    fn settle_alerts_awaiting_video(mut self: Pin<&mut Self>) {
        let now = Instant::now();
        let current = self.popup.alert().map(|a| a.review_id.clone());
        let playing = self.playing;
        let mut decided = Vec::new();
        self.as_mut()
            .rust_mut()
            .alerts_awaiting_video
            .retain(|(id, since)| {
                let shown = current.as_ref() == Some(id);
                let wait = shown
                    && !playing
                    && now.saturating_duration_since(*since) < NOTIFY_IF_NO_VIDEO_AFTER;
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
