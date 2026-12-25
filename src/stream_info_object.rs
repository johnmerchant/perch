//! `StreamInfo`: what the live video a player has open is (see
//! `stream_info`).

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module, so the crate's
// `unsafe_code = "deny"` is lifted for this file only. The generated glue
// also compares f64 properties for changes.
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
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// The player's source: a live URL.
        #[qproperty(QUrl, source)]
        /// go2rtc's name for the stream, or "" when it does not play. So
        /// are the others, or 0.
        #[qproperty(QString, stream)]
        #[qproperty(QString, codec)]
        #[qproperty(i32, width)]
        #[qproperty(i32, height)]
        #[qproperty(QString, audio)]
        /// The sound's samples per second, in thousands.
        #[qproperty(f64, audio_rate, cxx_name = "audioRate")]
        /// Frames a second, to one decimal; 0 until measured.
        #[qproperty(f64, frame_rate, cxx_name = "frameRate")]
        /// The video's megabits a second, to two decimals; 0 until measured.
        #[qproperty(f64, bit_rate, cxx_name = "bitRate")]
        type StreamInfo = super::StreamInfoRust;

        /// Look again.
        #[qinvokable]
        fn refresh(self: Pin<&mut Self>);
    }
}

use crate::{proxy, stream_info};
use core::pin::Pin;
use cxx_qt_lib::{QString, QUrl};

#[derive(Default)]
pub struct StreamInfoRust {
    source: QUrl,
    stream: QString,
    codec: QString,
    width: i32,
    height: i32,
    audio: QString,
    audio_rate: f64,
    frame_rate: f64,
    bit_rate: f64,
}

impl qobject::StreamInfo {
    pub fn refresh(mut self: Pin<&mut Self>) {
        let playing = proxy::stream_of(&self.source.to_string())
            .and_then(|s| stream_info::read(&s).map(|read| (s, read)));
        let (stream, (about, rates)) = playing.unwrap_or_default();
        let (audio, audio_rate) = about.audio.unwrap_or_default();
        let (frames, bits) = rates.map_or((0.0, 0.0), |r| (r.frames, r.bits));
        self.as_mut().set_stream(QString::from(&stream));
        self.as_mut().set_codec(QString::from(about.codec));
        self.as_mut().set_width(about.width.into());
        self.as_mut().set_height(about.height.into());
        self.as_mut().set_audio(QString::from(audio));
        self.as_mut().set_audio_rate(f64::from(audio_rate) / 1000.0);
        self.as_mut().set_frame_rate((frames * 10.0).round() / 10.0);
        self.set_bit_rate((bits / 10_000.0).round() / 100.0);
    }
}
