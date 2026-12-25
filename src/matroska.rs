//! Live video repacked for the player, from go2rtc's fragmented MP4 to
//! Matroska. `FFmpeg`'s MP4 reader keeps a record of every fragment and
//! sample for as long as a stream is open, and go2rtc sends a fragment for
//! each frame: a camera watched all day never stopped taking memory. Its
//! Matroska reader keeps next to nothing. The pictures and sound are the
//! same bytes. What this does not know is handed on as it came.

use crate::fmp4::{boxes, child, u16_at, Fragment, Init, Part, Reader};
use crate::stream_info::{About, Shared};
use crate::sync::lock;
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

/// The most to look at before the stream says what it is.
const MAX_HEAD: usize = 1 << 20;

/// A track as Matroska describes it.
#[derive(Debug, PartialEq)]
struct Codec {
    id: &'static str,
    private: Vec<u8>,
    shape: Shape,
}

#[derive(Debug, PartialEq)]
enum Shape {
    Video { width: u16, height: u16 },
    Audio { rate: u32, channels: u16 },
}

/// An element: its id, its size in 8 bytes, its contents.
fn element(id: &[u8], contents: &[u8]) -> Vec<u8> {
    let size = 0x0100_0000_0000_0000 | u64::try_from(contents.len()).unwrap_or(0);
    [id, &size.to_be_bytes(), contents].concat()
}

fn number(id: &[u8], value: u64) -> Vec<u8> {
    element(id, &value.to_be_bytes())
}

/// The `AudioSpecificConfig` in an `esds`: descriptor 5, in 4, in 3.
fn aac_config(esds: &[u8]) -> Option<&[u8]> {
    fn descriptor(data: &[u8], tag: u8) -> Option<&[u8]> {
        let (first, mut rest) = data.split_first()?;
        if *first != tag {
            return None;
        }
        let mut size = 0;
        for _ in 0..4 {
            let (byte, after) = rest.split_first()?;
            rest = after;
            size = size << 7 | usize::from(byte & 0x7F);
            if byte & 0x80 == 0 {
                break;
            }
        }
        rest.get(..size)
    }
    let stream = descriptor(esds.get(4..)?, 3)?;
    // No dependency, address or clock: none of the flags adds fields.
    if stream.get(2)? & 0xE0 != 0 {
        return None;
    }
    descriptor(descriptor(stream.get(3..)?, 4)?.get(13..)?, 5)
}

/// An MP4's `dOps` as the `OpusHead` that Matroska keeps: the same, but for
/// a name in front and the numbers' byte order.
fn opus_head(dops: &[u8]) -> Option<Vec<u8>> {
    let turned = |r: Range<usize>| Some(dops.get(r)?.iter().rev().copied().collect::<Vec<u8>>());
    Some(
        [
            &b"OpusHead\x01"[..],
            dops.get(1..2)?,
            &turned(2..4)?,
            &turned(4..8)?,
            &turned(8..10)?,
            dops.get(10..)?,
        ]
        .concat(),
    )
}

/// What a sample description (`stsd`) says; None for what Perch never asks
/// go2rtc for.
fn codec(data: &[u8], stsd: Range<usize>) -> Option<Codec> {
    let (kind, entry) = boxes(data, stsd.start.checked_add(8)?..stsd.end)?
        .into_iter()
        .next()?;
    let within = |skip: usize, kind: [u8; 4]| {
        let start = entry.start.checked_add(skip).filter(|s| *s <= entry.end)?;
        data.get(child(data, start..entry.end, kind)?)
    };
    let video = |id, kind| {
        Some(Codec {
            id,
            private: within(78, kind)?.to_vec(),
            shape: Shape::Video {
                width: u16_at(data, entry.start + 24)?,
                height: u16_at(data, entry.start + 26)?,
            },
        })
    };
    let audio = |id, private| {
        Some(Codec {
            id,
            private,
            shape: Shape::Audio {
                rate: u16_at(data, entry.start + 24)?.into(),
                channels: u16_at(data, entry.start + 16)?,
            },
        })
    };
    match &kind {
        b"avc1" | b"avc3" => video("V_MPEG4/ISO/AVC", *b"avcC"),
        b"hvc1" | b"hev1" => video("V_MPEGH/ISO/HEVC", *b"hvcC"),
        b"mp4a" => audio("A_AAC", aac_config(within(28, *b"esds")?)?.to_vec()),
        b"Opus" => audio("A_OPUS", opus_head(within(28, *b"dOps")?)?),
        b"fLaC" => audio(
            "A_FLAC",
            [b"fLaC", within(28, *b"dfLa")?.get(4..)?].concat(),
        ),
        _ => None,
    }
}

/// What it is, for people.
fn about(init: &Init) -> About {
    let mut about = About::default();
    for c in init
        .descriptions()
        .filter_map(|stsd| codec(&init.bytes, stsd?))
    {
        let name = match c.id {
            "V_MPEG4/ISO/AVC" => "H.264",
            "V_MPEGH/ISO/HEVC" => "H.265",
            "A_AAC" => "AAC",
            "A_OPUS" => "Opus",
            _ => "FLAC",
        };
        match c.shape {
            Shape::Video { width, height } => {
                (about.codec, about.width, about.height) = (name, width, height);
            }
            Shape::Audio { rate, .. } => about.audio = Some((name, rate)),
        }
    }
    about
}

/// Tell `meter` of a fragment's pictures.
fn measure(init: &Init, f: &Fragment, meter: &Shared) {
    let mut meter = lock(meter);
    for s in f.samples(init).iter().filter(|s| init.is_video(s.track)) {
        meter.frame(s.time, s.data.len(), Instant::now());
    }
}

/// Everything before the first frame.
fn header(init: &Init) -> Option<Vec<u8>> {
    let mut tracks = Vec::new();
    for (i, stsd) in init.descriptions().enumerate() {
        let c = codec(&init.bytes, stsd?)?;
        let number_of = u64::try_from(i + 1).ok()?;
        let (kind, shape) = match c.shape {
            Shape::Video { width, height } => {
                let size = [
                    number(&[0xB0], width.into()),
                    number(&[0xBA], height.into()),
                ];
                (1, element(&[0xE0], &size.concat()))
            }
            Shape::Audio { rate, channels } => {
                let sound = [
                    element(&[0xB5], &f64::from(rate).to_be_bytes()),
                    number(&[0x9F], channels.into()),
                ];
                (2, element(&[0xE1], &sound.concat()))
            }
        };
        let entry = [
            number(&[0xD7], number_of),
            number(&[0x73, 0xC5], number_of),
            number(&[0x83], kind),
            number(&[0x9C], 0), // no lacing
            element(&[0x86], c.id.as_bytes()),
            element(&[0x63, 0xA2], &c.private),
            shape,
        ];
        tracks.extend(element(&[0xAE], &entry.concat()));
    }
    let head = [
        element(&[0x42, 0x82], b"matroska"),
        number(&[0x42, 0x87], 4),
        number(&[0x42, 0x85], 2),
    ];
    let info = [
        number(&[0x2A, 0xD7, 0xB1], 1_000_000), // times are in ms
        element(&[0x4D, 0x80], b"Perch"),
        element(&[0x57, 0x41], b"Perch"),
    ];
    Some(
        [
            element(&[0x1A, 0x45, 0xDF, 0xA3], &head.concat()),
            // The segment, of no known size.
            vec![0x18, 0x53, 0x80, 0x67, 0x01],
            vec![0xFF; 7],
            element(&[0x15, 0x49, 0xA9, 0x66], &info.concat()),
            element(&[0x16, 0x54, 0xAE, 0x6B], &tracks),
        ]
        .concat(),
    )
}

/// A fragment's frames, each a cluster of its own so that none waits.
fn clusters(init: &Init, f: &Fragment, out: &mut Vec<u8>) {
    for s in f.samples(init) {
        let Some(data) = f.bytes.get(s.data.clone()) else {
            continue;
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Saturates.
        let time = (s.time.max(0.0) * 1000.0).round() as u64;
        // Tracks are few (`fmp4` sees to it): one byte says which.
        let track = 0x80 | u8::try_from(s.track + 1).unwrap_or(0x7F);
        // Only pictures are marked as places to start: the player lists
        // every one, and each piece of sound would be.
        let key = s.key && init.is_video(s.track);
        let block = [&[track, 0, 0, if key { 0x80 } else { 0 }], data].concat();
        let cluster = [number(&[0xE7], time), element(&[0xA3], &block)].concat();
        out.extend(element(&[0x1F, 0x43, 0xB6, 0x75], &cluster));
    }
}

enum State {
    /// What came so far, until the stream says what it is.
    Waiting(Vec<u8>),
    Repacking(Arc<Init>),
    AsItCame,
}

/// Repacks a stream given in pieces of any size.
pub struct Repack {
    reader: Reader,
    state: State,
    meter: Option<Shared>,
}

impl Default for Repack {
    fn default() -> Self {
        Self {
            reader: Reader::default(),
            state: State::Waiting(Vec::new()),
            meter: None,
        }
    }
}

impl Repack {
    /// One that tells `meter` what goes through it.
    pub fn measured(meter: Shared) -> Self {
        Self {
            meter: Some(meter),
            ..Self::default()
        }
    }

    /// The next piece for the player; maybe empty. None ends the stream: it
    /// is damaged, or has become another.
    pub fn feed(&mut self, data: Vec<u8>) -> Option<Vec<u8>> {
        if matches!(self.state, State::AsItCame) {
            return Some(data);
        }
        let mut parts = Vec::new();
        let read = self.reader.feed(&data, |p| parts.push(p));
        let mut out = Vec::new();
        if let State::Waiting(seen) = &mut self.state {
            seen.extend(data);
            let init = parts.iter().find_map(|p| match p {
                Part::Init(i) => Some(i.clone()),
                _ => None,
            });
            match init.and_then(|i| Some((header(&i)?, i))) {
                Some((head, init)) => {
                    out = head;
                    if let Some(meter) = &self.meter {
                        lock(meter).describe(about(&init));
                    }
                    self.state = State::Repacking(init);
                    // Only what follows the init segment is left to do.
                    let at = parts.iter().position(|p| matches!(p, Part::Init(_)));
                    parts.drain(..=at.unwrap_or(0));
                }
                None if read.is_err() || !parts.is_empty() || seen.len() > MAX_HEAD => {
                    let seen = std::mem::take(seen);
                    self.state = State::AsItCame;
                    self.reader = Reader::default();
                    return Some(seen);
                }
                None => return Some(out),
            }
        }
        let State::Repacking(init) = &self.state else {
            return Some(out);
        };
        for p in &parts {
            match p {
                Part::Fragment(f) => {
                    clusters(init, f, &mut out);
                    if let Some(meter) = &self.meter {
                        measure(init, f, meter);
                    }
                }
                Part::Damaged => {}
                Part::Init(_) => return None,
            }
        }
        (read.is_ok() || !out.is_empty()).then_some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fmp4::sample::{self, frame, video, DELTA, KEY};

    fn repack(pieces: &[&[u8]]) -> Vec<u8> {
        let mut r = Repack::default();
        pieces
            .iter()
            .filter_map(|p| r.feed(p.to_vec()))
            .flatten()
            .collect()
    }

    fn count(data: &[u8], what: &[u8]) -> usize {
        data.windows(what.len()).filter(|w| *w == what).count()
    }

    const CLUSTER: &[u8] = &[0x1F, 0x43, 0xB6, 0x75];

    #[test]
    fn the_same_wherever_the_stream_is_cut() {
        let stream = [
            sample::init(0),
            video(0, 50),
            frame(2, 1600, 1024, KEY, b"sound"),
            video(1, 20),
        ]
        .concat();
        let whole = repack(&[&stream]);
        assert_eq!(whole.get(..4), Some(&[0x1A, 0x45, 0xDF, 0xA3][..]));
        assert_eq!(count(&whole, b"V_MPEG4/ISO/AVC"), 1);
        assert_eq!(count(&whole, b"A_AAC"), 1);
        assert_eq!(count(&whole, CLUSTER), 3);
        for size in [1, 7, 100] {
            let pieces: Vec<&[u8]> = stream.chunks(size).collect();
            assert_eq!(repack(&pieces), whole, "{size}");
        }
    }

    #[test]
    fn a_frame_keeps_its_time_track_and_kind() {
        let out = repack(&[&sample::init(0), &frame(2, 24000, 1024, KEY, b"beep")]);
        let at = out.windows(4).position(|w| w == CLUSTER).unwrap();
        let mut want = number(&[0xE7], 1500);
        want.extend(element(&[0xA3], b"\x82\0\0\0beep"));
        assert_eq!(out[at + 12..], want);
        let of = |flags| repack(&[&sample::init(0), &frame(1, 0, 9000, flags, b"look")]);
        assert!(of(KEY).ends_with(b"\x81\0\0\x80look"));
        assert!(of(DELTA).ends_with(b"\x81\0\0\0look"));
    }

    #[test]
    fn what_it_does_not_know_is_handed_on() {
        for other in [
            b"<html>not video, whatever it says</html>".to_vec(),
            // A codec never asked for.
            sample::init_with(*b"av01"),
        ] {
            let pieces: Vec<&[u8]> = other.chunks(9).collect();
            assert_eq!(repack(&pieces), other);
            assert_eq!(
                repack(&[&other, &video(0, 9)]),
                [other, video(0, 9)].concat()
            );
        }
    }

    #[test]
    fn another_stream_or_damage_ends_it() {
        let mut r = Repack::default();
        assert!(r.feed(sample::init(0)).is_some());
        assert!(r.feed(video(0, 5)).is_some_and(|out| !out.is_empty()));
        assert!(r.feed(sample::init(1)).is_none());
        let mut r = Repack::default();
        assert!(r.feed(sample::init(0)).is_some());
        assert!(r.feed(vec![0; 16]).is_none());
    }

    #[test]
    fn says_what_goes_through() {
        let meter = crate::stream_info::open("repacked cam");
        let mut r = Repack::measured(meter);
        assert!(r.feed(sample::init(0)).is_some());
        for n in 0..50 {
            assert!(r.feed(video(n, 100)).is_some());
        }
        let (about, rates) = crate::stream_info::read("repacked cam").unwrap();
        assert_eq!(about.codec, "H.264");
        assert_eq!(about.audio.map(|(name, _)| name), Some("AAC"));
        assert!(rates.is_some_and(|r| r.frames > 0.0 && r.bits > 0.0));
    }

    #[test]
    fn sound_descriptions() {
        let esds = b"\0\0\0\0\x03\x80\x80\x19\0\x01\0\x04\x11\x40\x15\0\0\0\0\0\0\0\0\0\0\0\x05\x02\x14\x08\x06\x01\x02";
        assert_eq!(aac_config(esds), Some(&b"\x14\x08"[..]));
        assert_eq!(aac_config(&esds[..20]), None);
        assert_eq!(
            opus_head(b"\0\x02\x01\x38\0\0\xBB\x80\0\0\0").as_deref(),
            Some(&b"OpusHead\x01\x02\x38\x01\x80\xBB\0\0\0\0\0"[..])
        );
    }

    /// `PERCH_REPACK=in.mp4 cargo test -- --ignored repack_a_file` writes
    /// `in.mp4.mkv`, to look at with ffprobe.
    #[test]
    #[ignore = "for a file given by hand"]
    fn repack_a_file() {
        let path = std::env::var("PERCH_REPACK").unwrap();
        let data = std::fs::read(&path).unwrap();
        let mut r = Repack::default();
        let out: Vec<u8> = data
            .chunks(4096)
            .filter_map(|c| r.feed(c.to_vec()))
            .flatten()
            .collect();
        std::fs::write(path + ".mkv", out).unwrap();
    }
}
