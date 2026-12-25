#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    clippy::float_cmp,
    reason = "the bridge takes no attribute, and its glue is unsafe FFI that compares f64s"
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
        #[qproperty(QString, folder)]
        #[qproperty(bool, detections)]
        #[qproperty(QString, skip_cameras, cxx_name = "skipCameras")]
        #[qproperty(QString, skip_labels, cxx_name = "skipLabels")]
        #[qproperty(i32, days)]
        #[qproperty(i32, limit_gb, cxx_name = "limitGb")]
        #[qproperty(bool, spare_metered, cxx_name = "spareMetered")]
        #[qproperty(QString, folder_name, cxx_name = "folderName")]
        #[qproperty(i32, count)]
        #[qproperty(f64, megabytes)]
        #[qproperty(i32, waiting)]
        #[qproperty(bool, held)]
        #[qproperty(QString, last)]
        #[qproperty(QString, error)]
        type LocalCopies = super::LocalCopiesRust;

        #[qinvokable]
        #[cxx_name = "localPath"]
        fn local_path(&self, url: &QString) -> QString;
    }

    impl cxx_qt::Threading for LocalCopies {}
    impl cxx_qt::Initialize for LocalCopies {}
}

use crate::copies::{self, Copies, Options, Status};
use crate::feed::{self, News};
use crate::{frigate, native, power, session};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QUrl};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Default)]
pub struct LocalCopiesRust {
    active: bool,
    folder: QString,
    detections: bool,
    skip_cameras: QString,
    skip_labels: QString,
    days: i32,
    limit_gb: i32,
    spare_metered: bool,
    folder_name: QString,
    count: i32,
    megabytes: f64,
    waiting: i32,
    held: bool,
    last: QString,
    error: QString,
    apply_is_queued: bool,
    copies: Option<Arc<Copies>>,
    feed: Option<feed::Subscription>,
    metered_watch: Option<cxx_qt::QMetaObjectConnectionGuard>,
}

impl cxx_qt::Initialize for qobject::LocalCopies {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut()
            .on_active_changed(Self::apply_once_all_settings_are_in)
            .release();
        self.as_mut()
            .on_folder_changed(Self::apply_once_all_settings_are_in)
            .release();
        self.as_mut()
            .on_detections_changed(Self::apply_once_all_settings_are_in)
            .release();
        self.as_mut()
            .on_skip_cameras_changed(Self::apply_once_all_settings_are_in)
            .release();
        self.as_mut()
            .on_skip_labels_changed(Self::apply_once_all_settings_are_in)
            .release();
        self.as_mut()
            .on_days_changed(Self::apply_once_all_settings_are_in)
            .release();
        self.as_mut()
            .on_limit_gb_changed(Self::apply_once_all_settings_are_in)
            .release();
        self.on_spare_metered_changed(Self::apply_once_all_settings_are_in)
            .release();
    }
}

fn folder_name_for_people(folder: &str) -> String {
    if folder.starts_with("/run/") {
        Path::new(folder)
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    } else {
        folder.to_owned()
    }
}

impl qobject::LocalCopies {
    fn apply_once_all_settings_are_in(mut self: Pin<&mut Self>) {
        if self.apply_is_queued {
            return;
        }
        self.as_mut().rust_mut().apply_is_queued = true;
        let _ = self.qt_thread().queue(|mut this| {
            this.as_mut().rust_mut().apply_is_queued = false;
            this.apply();
        });
    }

    fn options(&self) -> Options {
        Options {
            folder: PathBuf::from(self.folder.to_string()),
            detections_too: self.detections,
            skip_cameras: frigate::muted(&self.skip_cameras.to_string()),
            skip_labels: frigate::muted(&self.skip_labels.to_string()),
            days: i64::from(self.days.max(1)),
            max_bytes: u64::try_from(self.limit_gb.max(1)).unwrap_or(1) << 30,
        }
    }

    fn apply(mut self: Pin<&mut Self>) {
        let name = folder_name_for_people(&self.folder.to_string());
        self.as_mut().set_folder_name(QString::from(name.as_str()));
        if !self.active || self.folder.is_empty() {
            self.as_mut().stop();
            return;
        }
        if let Some(copies) = &self.copies {
            copies.set_options(self.options());
        } else {
            self.as_mut().begin();
        }
        self.follow_network();
    }

    fn begin(mut self: Pin<&mut Self>) {
        let Some(index) = copies::index_file() else {
            return;
        };
        let qt_thread = self.qt_thread();
        let started = Copies::start(self.options(), index, session::current, move |status| {
            let _ = qt_thread.queue(move |this| this.show_unless_turned_off(&status));
        });
        let copies = match started {
            Ok(c) => Arc::new(c),
            Err(e) => {
                let message = format!("Could not start: {e}");
                self.set_error(QString::from(message.as_str()));
                return;
            }
        };
        let told = Arc::clone(&copies);
        let feed = feed::subscribe(move |news| match news {
            News::Review(update) => {
                if update["type"] == "end" {
                    let item = crate::model::from_value(&update["after"]);
                    told.ended(item);
                }
            }
            News::Connected => told.connected(),
        });
        self.as_mut().rust_mut().copies = Some(copies);
        self.as_mut().rust_mut().feed = Some(feed);
    }

    fn stop(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().feed = None;
        self.as_mut().rust_mut().metered_watch = None;
        if let Some(copies) = self.as_mut().rust_mut().copies.take() {
            copies.start_afresh_next_time();
        }
        self.as_mut().set_held(false);
        self.as_mut().set_waiting(0);
        self.set_error(QString::default());
    }

    fn follow_network(mut self: Pin<&mut Self>) {
        if !self.spare_metered {
            self.as_mut().rust_mut().metered_watch = None;
            self.hold(false);
        } else if let Some((_, metered)) = power::pretended() {
            self.hold(metered);
        } else if self.metered_watch.is_none() {
            let qt_thread = self.qt_thread();
            let watch = native::watch_metered(move |metered| {
                let _ = qt_thread.queue(move |this| {
                    if this.metered_watch.is_some() {
                        this.hold(metered);
                    }
                });
            });
            if let Some((metered, guard)) = watch {
                self.as_mut().rust_mut().metered_watch = Some(guard);
                self.hold(metered);
            }
        }
    }

    fn hold(mut self: Pin<&mut Self>, hold: bool) {
        if let Some(copies) = &self.copies {
            copies.set_hold(hold);
        }
        self.as_mut().set_held(hold);
    }

    fn show_unless_turned_off(mut self: Pin<&mut Self>, status: &Status) {
        let turned_off = self.copies.is_none();
        if turned_off {
            return;
        }
        let whole = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
        self.as_mut().set_count(whole(status.count));
        #[allow(clippy::cast_precision_loss, reason = "for showing")]
        self.as_mut()
            .set_megabytes(status.bytes as f64 / f64::from(1 << 20));
        self.as_mut().set_waiting(whole(status.waiting));
        self.as_mut()
            .set_last(QString::from(status.last_saved.as_str()));
        self.set_error(QString::from(status.last_error.as_str()));
    }

    pub fn local_path(&self, url: &QString) -> QString {
        QUrl::from(url).to_local_file().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_portal_folder_is_shown_by_its_name() {
        assert_eq!(
            super::folder_name_for_people("/run/user/1000/doc/ab12/Clips"),
            "Clips"
        );
        assert_eq!(
            super::folder_name_for_people("/home/me/Clips"),
            "/home/me/Clips"
        );
        assert_eq!(super::folder_name_for_people(""), "");
    }
}
