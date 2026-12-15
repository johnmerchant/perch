//! The `FrigateClient` QML element: connection state, camera list and events.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, server_url, cxx_name = "serverUrl")]
        #[qproperty(QString, version)]
        #[qproperty(QString, error)]
        #[qproperty(bool, busy)]
        #[qproperty(bool, connected)]
        #[qproperty(QStringList, cameras)]
        #[qproperty(QString, events_json, cxx_name = "eventsJson")]
        type FrigateClient = super::FrigateClientRust;

        /// Fetch the version and camera list from `serverUrl`.
        #[qinvokable]
        #[cxx_name = "connectToServer"]
        fn connect_to_server(self: Pin<&mut Self>);

        /// Fetch recent events into `eventsJson`; an empty camera means all.
        #[qinvokable]
        #[cxx_name = "refreshEvents"]
        fn refresh_events(self: Pin<&mut Self>, camera: &QString);

        #[qinvokable]
        #[cxx_name = "snapshotUrl"]
        fn snapshot_url(&self, camera: &QString, height: i32) -> QUrl;

        #[qinvokable]
        #[cxx_name = "eventThumbnailUrl"]
        fn event_thumbnail_url(&self, id: &QString) -> QUrl;

        #[qinvokable]
        #[cxx_name = "eventClipUrl"]
        fn event_clip_url(&self, id: &QString) -> QUrl;
    }

    impl cxx_qt::Threading for FrigateClient {}
}

use crate::frigate;
use core::pin::Pin;
use cxx_qt::Threading;
use cxx_qt_lib::{QString, QStringList, QUrl};

#[derive(Default)]
pub struct FrigateClientRust {
    server_url: QString,
    version: QString,
    error: QString,
    busy: bool,
    connected: bool,
    cameras: QStringList,
    events_json: QString,
}

impl qobject::FrigateClient {
    fn base(&self) -> String {
        self.server_url().to_string()
    }

    pub fn connect_to_server(mut self: Pin<&mut Self>) {
        let base = self.base();
        if base.trim().is_empty() {
            self.as_mut()
                .set_error(QString::from("Enter the address of your Frigate server."));
            return;
        }
        self.as_mut().set_busy(true);
        self.as_mut().set_error(QString::default());
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let client = frigate::Client::new(&base);
            let result = client.version().and_then(|v| Ok((v, client.config()?)));
            qt_thread
                .queue(move |mut this| {
                    this.as_mut().set_busy(false);
                    match result {
                        Ok((version, config)) => {
                            let mut cameras = QStringList::default();
                            for (name, cam) in &config.cameras {
                                if cam.enabled {
                                    cameras.append(QString::from(name.as_str()));
                                }
                            }
                            this.as_mut().set_version(QString::from(version.as_str()));
                            this.as_mut().set_cameras(cameras);
                            this.as_mut().set_connected(true);
                        }
                        Err(e) => {
                            this.as_mut().set_connected(false);
                            this.as_mut().set_error(QString::from(
                                format!("Could not reach Frigate: {e}").as_str(),
                            ));
                        }
                    }
                })
                .ok();
        });
    }

    pub fn refresh_events(self: Pin<&mut Self>, camera: &QString) {
        let base = self.base();
        let camera = camera.to_string();
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let client = frigate::Client::new(&base);
            let cam = (!camera.is_empty()).then_some(camera.as_str());
            let result = client.events(cam, 50);
            qt_thread
                .queue(move |mut this| match result {
                    Ok(events) => {
                        let json = serde_json::to_string(&events).unwrap_or_else(|_| "[]".into());
                        this.as_mut().set_events_json(QString::from(json.as_str()));
                    }
                    Err(e) => this.as_mut().set_error(QString::from(
                        format!("Could not load events: {e}").as_str(),
                    )),
                })
                .ok();
        });
    }

    pub fn snapshot_url(&self, camera: &QString, height: i32) -> QUrl {
        let url = frigate::snapshot_url(&self.base(), &camera.to_string(), height.max(1) as u32);
        QUrl::from(url.as_str())
    }

    pub fn event_thumbnail_url(&self, id: &QString) -> QUrl {
        QUrl::from(frigate::event_thumbnail_url(&self.base(), &id.to_string()).as_str())
    }

    pub fn event_clip_url(&self, id: &QString) -> QUrl {
        QUrl::from(frigate::event_clip_url(&self.base(), &id.to_string()).as_str())
    }
}
