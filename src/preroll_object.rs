//! `PreRoll`: pre-roll (see `preroll`) as QML sees it. Its properties say
//! what to keep; while they say nothing, it only holds them.

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module, so the crate's
// `unsafe_code = "deny"` is lifted for this file only. The generated code
// also boxes the Rust struct and compares the f64 properties for changes.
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
        /// Keep video: turned on, and connected. When this goes, so does
        /// everything kept.
        #[qproperty(bool, active)]
        /// Hold off for now (on battery, say): no video is downloaded or
        /// kept, but for the clips already cut.
        #[qproperty(bool, held)]
        /// Frigate's config (`FrigateClient.configJson`).
        #[qproperty(QString, config_json, cxx_name = "configJson")]
        /// The cameras, comma-separated.
        #[qproperty(QString, cameras)]
        /// How much to keep, in seconds.
        #[qproperty(i32, seconds)]
        /// The full stream, not the small one.
        #[qproperty(bool, full)]
        /// Keep what led up to detections too.
        #[qproperty(bool, detections)]
        /// Goes up whenever a clip, or a camera, comes or goes: pass it to
        /// `clipFor` and `keeps`, so that a binding follows.
        #[qproperty(i32, revision)]
        /// As of the last `measure`: GB a day downloaded, at the rate of
        /// the last seconds (0 until known), and MB of memory taken.
        #[qproperty(f64, daily)]
        #[qproperty(f64, memory)]
        /// Where `save` last saved, and why it could not ("" if it did).
        #[qproperty(QString, saved_to, cxx_name = "savedTo")]
        #[qproperty(QString, save_error, cxx_name = "saveError")]
        type PreRoll = super::PreRollRust;

        /// Video of `camera` is being kept.
        #[qinvokable]
        fn keeps(&self, camera: &QString, revision: i32) -> bool;

        /// The clip of what led up to a review item, or 0.
        #[qinvokable]
        #[cxx_name = "clipFor"]
        fn clip_for(&self, review: &QString, revision: i32) -> i32;

        /// Make a clip of `camera`'s last seconds, in place of the last one
        /// made so; 0 when there is no video yet.
        #[qinvokable]
        fn recent(&self, camera: &QString) -> i32;

        /// What the media player opens for a clip.
        #[qinvokable]
        #[cxx_name = "clipUrl"]
        fn clip_url(&self, clip: i32) -> QString;

        /// When a clip starts (seconds since the epoch).
        #[qinvokable]
        #[cxx_name = "clipStart"]
        fn clip_start(&self, clip: i32) -> f64;

        /// Save a clip to a file:// URL; `saved` follows.
        #[qinvokable]
        fn save(&self, clip: i32, dest: &QString);

        /// A clip was saved, or not: see `savedTo` and `saveError`.
        #[qsignal]
        fn saved(self: Pin<&mut Self>);

        /// Bring `daily` and `memory` up to date.
        #[qinvokable]
        fn measure(self: Pin<&mut Self>);

        /// What to expect of one camera, before measuring: GB a day, and MB
        /// of memory for `seconds`.
        #[qinvokable]
        #[cxx_name = "typicalDaily"]
        fn typical_daily(&self, full: bool) -> f64;
        #[qinvokable]
        #[cxx_name = "typicalMemory"]
        fn typical_memory(&self, full: bool, seconds: i32) -> f64;
    }

    impl cxx_qt::Threading for PreRoll {}
    impl cxx_qt::Initialize for PreRoll {}
}

use crate::{frigate, preroll, proxy, session};
use core::pin::Pin;
use cxx_qt::Threading;
use cxx_qt_lib::{QString, QUrl};
use std::time::Duration;

#[derive(Default)]
pub struct PreRollRust {
    active: bool,
    held: bool,
    config_json: QString,
    cameras: QString,
    seconds: i32,
    full: bool,
    detections: bool,
    revision: i32,
    daily: f64,
    memory: f64,
    saved_to: QString,
    save_error: QString,
}

/// Bytes a second a camera's streams usually take: 0.5 and 4 Mbit/s.
fn typical_rate(full: bool) -> f64 {
    if full {
        500_000.0
    } else {
        62_500.0
    }
}

/// The least and most to keep, in seconds.
const SECONDS: std::ops::RangeInclusive<i32> = 10..=120;

/// The cameras to keep and their streams: those of `chosen` Frigate has.
fn wanted(config: &frigate::Config, chosen: &str, full: bool) -> Vec<(String, String)> {
    let chosen = frigate::muted(chosen);
    let quality = if full { "main" } else { "sub" };
    config
        .cameras()
        .into_iter()
        .filter(|c| chosen.contains(c))
        .map(|c| {
            let stream = config.live_stream(&c, quality);
            (c, stream)
        })
        .collect()
}

impl cxx_qt::Initialize for qobject::PreRoll {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().on_active_changed(Self::apply).release();
        self.as_mut().on_held_changed(Self::apply).release();
        self.as_mut().on_config_json_changed(Self::apply).release();
        self.as_mut().on_cameras_changed(Self::apply).release();
        self.as_mut().on_seconds_changed(Self::apply).release();
        self.as_mut().on_full_changed(Self::apply).release();
        self.as_mut().on_detections_changed(Self::apply).release();
    }
}

impl qobject::PreRoll {
    /// Something to keep, or not, changed.
    fn apply(mut self: Pin<&mut Self>) {
        let settings = self.active().then(|| preroll::Settings {
            cameras: if *self.held() {
                Vec::new()
            } else {
                let config = frigate::Config::parse(&self.config_json().to_string());
                wanted(&config, &self.cameras().to_string(), *self.full())
            },
            keep: Duration::from_secs(
                (*self.seconds())
                    .clamp(*SECONDS.start(), *SECONDS.end())
                    .unsigned_abs()
                    .into(),
            ),
            detections: *self.detections(),
        });
        let qt_thread = self.qt_thread();
        preroll::configure(settings, move || {
            let _ = qt_thread.queue(Self::changed);
        });
        self.as_mut().changed();
    }

    fn changed(self: Pin<&mut Self>) {
        let next = self.revision().wrapping_add(1);
        self.set_revision(next);
    }

    pub fn keeps(&self, camera: &QString, _revision: i32) -> bool {
        preroll::keeps(&camera.to_string())
    }

    pub fn clip_for(&self, review: &QString, _revision: i32) -> i32 {
        preroll::clip_for(&review.to_string())
    }

    pub fn recent(&self, camera: &QString) -> i32 {
        preroll::recent(&camera.to_string())
    }

    pub fn clip_url(&self, clip: i32) -> QString {
        QString::from(proxy::clip_url(clip).as_str())
    }

    pub fn clip_start(&self, clip: i32) -> f64 {
        preroll::clip(clip).map_or(0.0, |c| c.start)
    }

    pub fn save(&self, clip: i32, dest: &QString) {
        let dest = dest.clone();
        let path = QUrl::from(&dest).to_local_file();
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let saved = || -> Result<(), session::BoxError> {
                let clip = preroll::clip(clip).ok_or("it is no longer kept")?;
                let path = path.ok_or("not a local file")?.to_string();
                let mut file = std::fs::File::create(path)?;
                std::io::copy(&mut clip.reader(0), &mut file)?;
                Ok(())
            };
            let error = saved().err().map(|e| e.to_string()).unwrap_or_default();
            let _ = qt_thread.queue(move |mut this| {
                this.as_mut().set_saved_to(dest);
                this.as_mut().set_save_error(QString::from(error.as_str()));
                this.saved();
            });
        });
    }

    pub fn measure(mut self: Pin<&mut Self>) {
        let (rate, held) = preroll::usage();
        #[allow(clippy::cast_precision_loss)]
        let held = held as f64;
        self.as_mut().set_daily(rate * 86400.0 / 1e9);
        self.as_mut().set_memory(held / 1e6);
    }

    pub fn typical_daily(&self, full: bool) -> f64 {
        typical_rate(full) * 86400.0 / 1e9
    }

    pub fn typical_memory(&self, full: bool, seconds: i32) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let cap = preroll::PER_CAMERA as f64;
        // Up to a few seconds more, to start at a key frame.
        (typical_rate(full) * f64::from(seconds + 4)).min(cap) / 1e6
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_chosen_cameras_frigate_has() {
        let config = frigate::Config::parse(
            r#"{"cameras": {
                "a": {"live": {"streams": {"Main": "a_main", "Sub": "a_sub"}}},
                "b": {}, "c": {}}}"#,
        );
        let pair = |c: &str, s: &str| (c.to_owned(), s.to_owned());
        assert_eq!(
            wanted(&config, "b,a,gone", false),
            [pair("a", "a_sub"), pair("b", "b")]
        );
        assert_eq!(wanted(&config, "a", true), [pair("a", "a_main")]);
        assert_eq!(wanted(&config, "", false), []);
    }
}
