//! G.711, the telephone's sound: 8000 samples a second in a byte each, on
//! a logarithmic scale. Cameras with a speaker take it as A-law or μ-law.

/// Samples a second.
pub const RATE: u32 = 8000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Law {
    /// PCMA
    A,
    /// PCMU
    Mu,
}

/// The segment a magnitude falls in (0 to 7) counting from `lowest`, the
/// highest bit of the first one.
fn segment(magnitude: u16, lowest: u32) -> u16 {
    let top = 15 - magnitude.leading_zeros().min(15);
    u16::try_from(top.saturating_sub(lowest).min(7)).unwrap_or(7)
}

pub fn encode(law: Law, sample: i16) -> u8 {
    let code = match law {
        Law::A => {
            // Negative values one down, so they mirror the positive ones.
            let (sign, m) = if sample >= 0 {
                (0x80, sample.unsigned_abs())
            } else {
                (0, (!sample).unsigned_abs())
            };
            // Two segments share the smallest step.
            let seg = segment(m, 7);
            let seg = if m < 256 { 0 } else { seg };
            let step = if seg < 2 { 4 } else { seg + 3 };
            (sign | (seg << 4) | (m >> step & 0x0f)) ^ 0x55
        }
        Law::Mu => {
            let sign = if sample < 0 { 0x80 } else { 0 };
            let m = sample.unsigned_abs().min(32635) + 132;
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

    /// Every sample comes back as near as the scale allows: within a 32nd
    /// of itself (μ-law's starts 132 below zero), or the smallest step.
    #[test]
    fn round_trips() {
        for law in [Law::A, Law::Mu] {
            for sample in (i16::MIN..=i16::MAX).step_by(7) {
                let back = i32::from(decode(law, encode(law, sample)));
                let off = (back - i32::from(sample)).abs();
                let most = ((i32::from(sample).abs() + 132) / 32).max(16);
                assert!(off <= most + 1, "{law:?} {sample} came back as {back}");
            }
        }
    }
}
