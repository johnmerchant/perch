pub const SAMPLES_PER_SECOND: u32 = 8000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Law {
    A,
    Mu,
}

fn segment(magnitude: u16, lowest_top_bit: u32) -> u16 {
    let top = 15 - magnitude.leading_zeros().min(15);
    u16::try_from(top.saturating_sub(lowest_top_bit).min(7)).unwrap_or(7)
}

const MU_LAW_BIAS: u16 = 132;

pub fn encode(law: Law, sample: i16) -> u8 {
    let code = match law {
        Law::A => {
            let (sign, m) = if sample >= 0 {
                (0x80, sample.unsigned_abs())
            } else {
                let mirrors_the_positive_ones = !sample;
                (0, mirrors_the_positive_ones.unsigned_abs())
            };
            let seg = segment(m, 7);
            let seg = if m < 256 { 0 } else { seg };
            let shares_the_smallest_step = seg < 2;
            let step = if shares_the_smallest_step { 4 } else { seg + 3 };
            (sign | (seg << 4) | (m >> step & 0x0f)) ^ 0x55
        }
        Law::Mu => {
            let sign = if sample < 0 { 0x80 } else { 0 };
            let m = sample.unsigned_abs().min(32635) + MU_LAW_BIAS;
            let seg = segment(m, 7);
            !(sign | (seg << 4) | (m >> (seg + 3) & 0x0f))
        }
    };
    code.to_le_bytes()[0]
}

#[cfg(test)]
pub fn decode(law: Law, code: u8) -> i16 {
    match law {
        Law::A => {
            let code = code ^ 0x55;
            let seg = u32::from(code >> 4 & 7);
            let low = i16::from(code & 0x0f) << 4 | 8;
            let m = if seg == 0 {
                low
            } else {
                (low + 0x100) << (seg - 1)
            };
            if code & 0x80 == 0 {
                -m
            } else {
                m
            }
        }
        Law::Mu => {
            let code = !code;
            let seg = u32::from(code >> 4 & 7);
            let m = ((i16::from(code & 0x0f) << 3 | 0x84) << seg) - 0x84;
            if code & 0x80 == 0 {
                m
            } else {
                -m
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
                let a_32nd = (i32::from(sample).abs() + i32::from(MU_LAW_BIAS)) / 32;
                let most = a_32nd.max(smallest_step);
                assert!(off <= most + 1, "{law:?} {sample} came back as {back}");
            }
        }
    }
}
