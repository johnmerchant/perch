#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    reason = "cxx-qt generates unsafe FFI glue, and Qt hands out the device by pointer"
)]

use cxx::{type_id, ExternType, UniquePtr};
use std::pin::Pin;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/common.h");
        include!("cxx-qt-lib/qbytearray.h");
        type QByteArray = cxx_qt_lib::QByteArray;
        include!(<QtMultimedia/QAudioFormat>);
        type QAudioFormat;
        include!(<QtMultimedia/QAudioSource>);
        type QAudioSource;
    }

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

        fn start(self: Pin<&mut QAudioSource>) -> *mut QIODevice;
        fn stop(self: Pin<&mut QAudioSource>);
        #[cxx_name = "readAll"]
        fn read_all(self: Pin<&mut QIODevice>) -> QByteArray;
    }

    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        #[cxx_name = "make_unique"]
        fn new_format() -> UniquePtr<QAudioFormat>;
        #[cxx_name = "make_unique"]
        fn new_default_input(format: &QAudioFormat) -> UniquePtr<QAudioSource>;
    }
}

#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct SampleFormat(u16);

// SAFETY: an enum of quint16.
unsafe impl ExternType for SampleFormat {
    type Id = type_id!("QAudioFormat::SampleFormat");
    type Kind = cxx::kind::Trivial;
}

const QAUDIOFORMAT_INT16: SampleFormat = SampleFormat(2);

type EmittedOnlyByQt = fn(Pin<&mut ffi::QIODevice>);
const _: EmittedOnlyByQt = ffi::QIODevice::ready_read;

pub struct OpenMicrophone {
    source: UniquePtr<ffi::QAudioSource>,
}

fn take_whole_samples(bytes: &mut Vec<u8>) -> Vec<i16> {
    let whole = bytes.len() / 2 * 2;
    let samples = bytes[..whole]
        .as_chunks()
        .0
        .iter()
        .map(|b| i16::from_ne_bytes(*b))
        .collect();
    bytes.drain(..whole);
    samples
}

impl OpenMicrophone {
    pub fn open_on_qt_thread(mut hear: impl FnMut(Vec<i16>) + Send + 'static) -> Option<Self> {
        let mut format = ffi::new_format();
        let mut f = format.as_mut()?;
        f.as_mut()
            .set_sample_rate(i32::try_from(crate::g711::SAMPLES_PER_SECOND).ok()?);
        f.as_mut().set_channel_count(1);
        f.set_sample_format(QAUDIOFORMAT_INT16);
        let mut source = ffi::new_default_input(format.as_ref()?);
        let device = source.as_mut()?.start();
        // SAFETY: null when the device did not open, else alive until the source stops.
        let device = unsafe { device.as_mut() }?;
        // SAFETY: Qt never moves the device.
        let device = unsafe { Pin::new_unchecked(device) };
        let mut bytes = Vec::new();
        device
            .on_ready_read(move |device| {
                bytes.extend_from_slice(device.read_all().as_slice());
                hear(take_whole_samples(&mut bytes));
            })
            .release();
        Some(Self { source })
    }
}

impl Drop for OpenMicrophone {
    fn drop(&mut self) {
        if let Some(source) = self.source.as_mut() {
            source.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::take_whole_samples;

    #[test]
    fn a_sample_split_between_two_reads_is_kept_whole() {
        let [a, b] = 1234_i16.to_ne_bytes();
        let [c, d] = (-5678_i16).to_ne_bytes();
        let mut bytes = vec![a, b, c];
        assert_eq!(take_whole_samples(&mut bytes), [1234]);
        bytes.push(d);
        assert_eq!(take_whole_samples(&mut bytes), [-5678]);
        assert_eq!(bytes, Vec::<u8>::new());
    }
}
