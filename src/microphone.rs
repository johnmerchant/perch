//! The microphone, through Qt Multimedia (which Perch plays video with
//! anyway): the default input, as 8000 samples a second. It is open while
//! a `Microphone` exists, and only `talk_object` makes one.

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module; `open` also reaches the
// device Qt hands out by pointer. So the crate's `unsafe_code = "deny"` is
// lifted for this file only.
#![allow(unsafe_code, clippy::multiple_unsafe_ops_per_block)]

use cxx::{type_id, ExternType, UniquePtr};
use std::pin::Pin;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/common.h");
        include!("cxx-qt-lib/qbytearray.h");
        type QByteArray = cxx_qt_lib::QByteArray;
        include!("cxx-qt-lib/qtypes.h");
        #[cxx_name = "qsizetype"]
        type QSizeType = cxx_qt_lib::qsizetype;
        include!(<QtMultimedia/QAudioFormat>);
        type QAudioFormat;
        include!(<QtMultimedia/QAudioSource>);
        type QAudioSource;
    }

    // A type nested in the class: the namespace path names it.
    #[namespace = "QAudioFormat"]
    unsafe extern "C++" {
        type SampleFormat = super::SampleFormat;
    }

    unsafe extern "C++Qt" {
        include!(<QtCore/QIODevice>);
        #[qobject]
        type QIODevice;

        #[qsignal]
        #[cxx_name = "readyRead"]
        fn ready_read(self: Pin<&mut QIODevice>);
    }

    unsafe extern "C++" {
        #[cxx_name = "setSampleRate"]
        fn set_sample_rate(self: Pin<&mut QAudioFormat>, rate: i32);
        #[cxx_name = "setChannelCount"]
        fn set_channel_count(self: Pin<&mut QAudioFormat>, channels: i32);
        #[cxx_name = "setSampleFormat"]
        fn set_sample_format(self: Pin<&mut QAudioFormat>, format: SampleFormat);

        #[cxx_name = "setBufferSize"]
        fn set_buffer_size(self: Pin<&mut QAudioSource>, bytes: QSizeType);

        /// Open the device; what it hears comes through what this returns,
        /// which belongs to the source.
        fn start(self: Pin<&mut QAudioSource>) -> *mut QIODevice;
        fn stop(self: Pin<&mut QAudioSource>);
        #[cxx_name = "readAll"]
        fn read_all(self: Pin<&mut QIODevice>) -> QByteArray;
    }

    // cxx-qt-lib's generic helpers, instantiated for the types above.
    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        #[cxx_name = "make_unique"]
        fn new_format() -> UniquePtr<QAudioFormat>;
        /// The default input, with no parent.
        #[cxx_name = "make_unique"]
        fn new_source(format: &QAudioFormat) -> UniquePtr<QAudioSource>;
    }
}

/// `QAudioFormat::SampleFormat`, an enum of `quint16`.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct SampleFormat(u16);

// SAFETY: an enum of quint16.
unsafe impl ExternType for SampleFormat {
    type Id = type_id!("QAudioFormat::SampleFormat");
    type Kind = cxx::kind::Trivial;
}

/// `QAudioFormat::Int16`.
const INT16: SampleFormat = SampleFormat(2);

// Qt emits it; Perch only connects to it, which rustc doesn't count as a
// use of the emitter.
const _: fn(Pin<&mut ffi::QIODevice>) = ffi::QIODevice::ready_read;

/// 40 ms of 16-bit sound: how much the device may gather before handing it
/// over.
const BUFFER: isize = 640;

/// The open microphone. Dropping it closes the device at once.
pub struct Microphone {
    source: UniquePtr<ffi::QAudioSource>,
}

impl Microphone {
    /// Open the default input, handing on what it hears as it comes. Call
    /// it, and drop what it returns, on the Qt thread.
    pub fn open(mut hear: impl FnMut(Vec<i16>) + Send + 'static) -> Option<Self> {
        let mut format = ffi::new_format();
        let mut f = format.as_mut()?;
        f.as_mut()
            .set_sample_rate(i32::try_from(crate::g711::RATE).ok()?);
        f.as_mut().set_channel_count(1);
        f.set_sample_format(INT16);
        let mut source = ffi::new_source(format.as_ref()?);
        // Unasked, a sound server may hand over seconds at a time.
        source.as_mut()?.set_buffer_size(BUFFER.into());
        let device = source.as_mut()?.start();
        // SAFETY: the source's own, alive until the source stops, and never
        // moved; null when the device did not open.
        let device = unsafe { device.as_mut() }?;
        // SAFETY: as above.
        let device = unsafe { Pin::new_unchecked(device) };
        // A sample may be split between two reads.
        let mut bytes = Vec::new();
        device
            .on_ready_read(move |device| {
                bytes.extend_from_slice(device.read_all().as_slice());
                let whole = bytes.len() / 2 * 2;
                let samples = bytes[..whole]
                    .as_chunks()
                    .0
                    .iter()
                    .map(|b| i16::from_ne_bytes(*b))
                    .collect();
                bytes.drain(..whole);
                hear(samples);
            })
            .release();
        Some(Self { source })
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        if let Some(source) = self.source.as_mut() {
            source.stop();
        }
    }
}
