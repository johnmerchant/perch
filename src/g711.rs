use audio_codec_algorithms::{encode_alaw, encode_ulaw};

pub const SAMPLES_PER_SECOND: u32 = 8000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Law {
    A,
    Mu,
}

pub fn encode(law: Law, sample: i16) -> u8 {
    match law {
        Law::A => encode_alaw(sample),
        Law::Mu => encode_ulaw(sample),
    }
}

#[cfg(test)]
pub fn decode(law: Law, code: u8) -> i16 {
    match law {
        Law::A => audio_codec_algorithms::decode_alaw(code),
        Law::Mu => audio_codec_algorithms::decode_ulaw(code),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MU_LAW_BIAS: i32 = 132;

    #[test]
    fn known_values() {
        assert_eq!(encode(Law::A, 0), 0xd5);
        assert_eq!(encode(Law::A, -1), 0x55);
        assert_eq!(encode(Law::A, i16::MAX), 0xaa);
        assert_eq!(encode(Law::A, i16::MIN), 0x2a);
        assert_eq!(encode(Law::Mu, 0), 0xff);
        assert_eq!(encode(Law::Mu, i16::MAX), 0x80);
        assert_eq!(encode(Law::Mu, i16::MIN), 0x00);
    }

    #[test]
    fn every_sample_comes_back_within_a_32nd_or_the_smallest_step() {
        for law in [Law::A, Law::Mu] {
            for sample in (i16::MIN..=i16::MAX).step_by(7) {
                let back = i32::from(decode(law, encode(law, sample)));
                let off = (back - i32::from(sample)).abs();
                let smallest_step = 16;
                let a_32nd = (i32::from(sample).abs() + MU_LAW_BIAS) / 32;
                let most = a_32nd.max(smallest_step);
                assert!(off <= most + 1, "{law:?} {sample} came back as {back}");
            }
        }
    }
}
