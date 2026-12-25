#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    clippy::float_cmp,
    reason = "the bridge takes no attribute, and its glue is unsafe FFI that boxes and compares f64s"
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
        #[qproperty(bool, held)]
        #[qproperty(QString, config_json, cxx_name = "configJson")]
        #[qproperty(QString, cameras)]
        #[qproperty(i32, seconds)]
        #[qproperty(bool, full)]
        #[qproperty(bool, detections)]
        #[qproperty(i32, revision)]
        #[qproperty(f64, daily)]
        #[qproperty(f64, memory)]
        #[qproperty(QString, saved_to, cxx_name = "savedTo")]
        #[qproperty(QString, save_error, cxx_name = "saveError")]
        type PreRoll = super::PreRollRust;

        #[qinvokable]
        fn keeps(&self, camera: &QString, revision: i32) -> bool;

        #[qinvokable]
        #[cxx_name = "clipFor"]
        fn clip_for(&self, review: &QString, revision: i32) -> i32;

        #[qinvokable]
        fn recent(&self, camera: &QString) -> i32;

        #[qinvokable]
        #[cxx_name = "clipUrl"]
        fn clip_url(&self, clip: i32) -> QString;

        #[qinvokable]
        #[cxx_name = "clipStart"]
        fn clip_start(&self, clip: i32) -> f64;

        #[qinvokable]
        fn save(&self, clip: i32, dest: &QString);

        #[qsignal]
        fn saved(self: Pin<&mut Self>);

        #[qinvokable]
        fn measure(self: Pin<&mut Self>);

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

fn typical_bytes_per_second(full: bool) -> f64 {
    let bits_per_second = if full { 4_000_000.0 } else { 500_000.0 };
    bits_per_second / 8.0
}

const SECONDS_BACK_TO_A_KEY_FRAME: i32 = 4;
const SECONDS_TO_KEEP: std::ops::RangeInclusive<i32> = 10..=120;

fn chosen_streams_frigate_has(
    config: &frigate::Config,
    chosen: &str,
    full: bool,
) -> Vec<(String, String)> {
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
    fn apply(mut self: Pin<&mut Self>) {
        let settings = self.active().then(|| preroll::Settings {
            cameras_and_streams: if *self.held() {
                Vec::new()
            } else {
                let config = frigate::Config::parse(&self.config_json().to_string());
                chosen_streams_frigate_has(&config, &self.cameras().to_string(), *self.full())
            },
            keep: Duration::from_secs(
                (*self.seconds())
                    .clamp(*SECONDS_TO_KEEP.start(), *SECONDS_TO_KEEP.end())
                    .unsigned_abs()
                    .into(),
            ),
            clips_for_detections: *self.detections(),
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
        preroll::clip(clip).map_or(0.0, |c| c.starts_at_epoch_seconds)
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
        let usage = preroll::usage();
        #[allow(clippy::cast_precision_loss)]
        let held_bytes = usage.held_bytes as f64;
        self.as_mut()
            .set_daily(usage.downloaded_bytes_per_second * 86400.0 / 1e9);
        self.as_mut().set_memory(held_bytes / 1e6);
    }

    pub fn typical_daily(&self, full: bool) -> f64 {
        typical_bytes_per_second(full) * 86400.0 / 1e9
    }

    pub fn typical_memory(&self, full: bool, seconds: i32) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let cap = preroll::MAX_RING_BYTES_PER_CAMERA as f64;
        (typical_bytes_per_second(full) * f64::from(seconds + SECONDS_BACK_TO_A_KEY_FRAME)).min(cap)
            / 1e6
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
            chosen_streams_frigate_has(&config, "b,a,gone", false),
            [pair("a", "a_sub"), pair("b", "b")]
        );
        assert_eq!(
            chosen_streams_frigate_has(&config, "a", true),
            [pair("a", "a_main")]
        );
        assert_eq!(chosen_streams_frigate_has(&config, "", false), []);
    }
}
