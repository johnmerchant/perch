//! `LocalCopies`: saves clips of alerts to a folder on this computer while
//! turned on, and says how it is going. The work is in `copies`.

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module, so the crate's
// `unsafe_code = "deny"` is lifted for this file only. The generated code
// also compares the f64 property for changes.
#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    clippy::float_cmp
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
        /// The settings: whether, where to (a path), and what to save.
        #[qproperty(bool, active)]
        #[qproperty(QString, folder)]
        #[qproperty(bool, detections)]
        /// Left out, comma-separated.
        #[qproperty(QString, skip_cameras, cxx_name = "skipCameras")]
        #[qproperty(QString, skip_labels, cxx_name = "skipLabels")]
        /// How long to keep a clip, and how much all of them may take (GB).
        #[qproperty(i32, days)]
        #[qproperty(i32, limit_gb, cxx_name = "limitGb")]
        /// Wait while the network is metered.
        #[qproperty(bool, spare_metered, cxx_name = "spareMetered")]
        /// The folder's name, for showing.
        #[qproperty(QString, folder_name, cxx_name = "folderName")]
        /// Clips kept, their size (MB), and those waiting to be saved.
        #[qproperty(i32, count)]
        #[qproperty(f64, megabytes)]
        #[qproperty(i32, waiting)]
        /// Holding back for a metered network now.
        #[qproperty(bool, held)]
        /// The last clip saved since Perch started, and the last problem.
        #[qproperty(QString, last)]
        #[qproperty(QString, error)]
        type LocalCopies = super::LocalCopiesRust;

        /// The path of a file:// URL, from the folder dialog.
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
use std::sync::{Arc, Mutex};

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
    /// A change to the settings is about to be applied.
    pending: bool,
    /// All only while active.
    copies: Option<Arc<Mutex<Copies>>>,
    feed: Option<feed::Subscription>,
    metered_watch: Option<cxx_qt::QMetaObjectConnectionGuard>,
}

impl cxx_qt::Initialize for qobject::LocalCopies {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().on_active_changed(Self::soon).release();
        self.as_mut().on_folder_changed(Self::soon).release();
        self.as_mut().on_detections_changed(Self::soon).release();
        self.as_mut().on_skip_cameras_changed(Self::soon).release();
        self.as_mut().on_skip_labels_changed(Self::soon).release();
        self.as_mut().on_days_changed(Self::soon).release();
        self.as_mut().on_limit_gb_changed(Self::soon).release();
        self.on_spare_metered_changed(Self::soon).release();
    }
}

/// A folder's name to show: its path, or only its name for one the Flatpak
/// portal lends, whose path means nothing to people.
fn shown(folder: &str) -> String {
    if folder.starts_with("/run/") {
        Path::new(folder)
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    } else {
        folder.to_owned()
    }
}

impl qobject::LocalCopies {
    /// Apply the settings once they are all in: they come one by one, at
    /// start-up above all, and half of them could save the wrong clips.
    fn soon(mut self: Pin<&mut Self>) {
        if self.pending {
            return;
        }
        self.as_mut().rust_mut().pending = true;
        let _ = self.qt_thread().queue(|mut this| {
            this.as_mut().rust_mut().pending = false;
            this.apply();
        });
    }

    fn options(&self) -> Options {
        Options {
            folder: PathBuf::from(self.folder.to_string()),
            detections: self.detections,
            skip_cameras: frigate::muted(&self.skip_cameras.to_string()),
            skip_labels: frigate::muted(&self.skip_labels.to_string()),
            days: i64::from(self.days.max(1)),
            max_bytes: u64::try_from(self.limit_gb.max(1)).unwrap_or(1) << 30,
        }
    }

    fn apply(mut self: Pin<&mut Self>) {
        let name = shown(&self.folder.to_string());
        self.as_mut().set_folder_name(QString::from(name.as_str()));
        if !self.active || self.folder.is_empty() {
            self.as_mut().stop();
            return;
        }
        if let Some(copies) = &self.copies {
            crate::sync::lock(copies).set_options(self.options());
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
            let _ = qt_thread.queue(move |this| this.show(&status));
        });
        let copies = match started {
            Ok(c) => Arc::new(Mutex::new(c)),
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
                    crate::sync::lock(&told).ended(item);
                }
            }
            News::Connected => crate::sync::lock(&told).connected(),
        });
        self.as_mut().rust_mut().copies = Some(copies);
        self.as_mut().rust_mut().feed = Some(feed);
    }

    /// Turned off, or left without a folder.
    fn stop(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().feed = None;
        self.as_mut().rust_mut().metered_watch = None;
        if let Some(copies) = self.as_mut().rust_mut().copies.take() {
            // What happens while it is off is not to be fetched later.
            crate::sync::lock(&copies).forget();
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
            crate::sync::lock(copies).set_hold(hold);
        }
        self.as_mut().set_held(hold);
    }

    fn show(mut self: Pin<&mut Self>, status: &Status) {
        // One still on its way when it was turned off.
        if self.copies.is_none() {
            return;
        }
        let whole = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
        self.as_mut().set_count(whole(status.count));
        #[allow(clippy::cast_precision_loss)] // For showing.
        self.as_mut()
            .set_megabytes(status.bytes as f64 / f64::from(1 << 20));
        self.as_mut().set_waiting(whole(status.waiting));
        self.as_mut().set_last(QString::from(status.last.as_str()));
        self.set_error(QString::from(status.error.as_str()));
    }

    pub fn local_path(&self, url: &QString) -> QString {
        QUrl::from(url).to_local_file().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_portal_folder_is_shown_by_its_name() {
        assert_eq!(super::shown("/run/user/1000/doc/ab12/Clips"), "Clips");
        assert_eq!(super::shown("/home/me/Clips"), "/home/me/Clips");
        assert_eq!(super::shown(""), "");
    }
}
