//! Fragmented MP4 as go2rtc streams it: an init segment (`ftyp` and `moov`),
//! then a `moof` and `mdat` for every frame of every track. This splits the
//! stream into those parts, says which start with a video key frame, and
//! moves their times, so that a stretch from the middle of a stream plays
//! from 0. Nothing is decoded, and nothing here trusts a size or a count:
//! what does not parse is refused.

use std::ops::Range;
use std::sync::Arc;

/// The largest box taken: a fragment holds a frame, or a second of video.
pub const MAX_BOX: usize = 8 << 20;
/// The largest `moov`: go2rtc's is under 2 KB.
const MAX_INIT: usize = 256 << 10;
/// Tracks in one stream: a camera has two.
const MAX_TRACKS: usize = 8;
/// Samples in one `trun`.
const MAX_SAMPLES: usize = 1 << 16;
/// How far from the end of what came before a fragment may lie, in
/// seconds, and still belong after it.
const MAX_JUMP: f64 = 5.0;

#[derive(Debug, Clone, PartialEq)]
struct Track {
    id: u32,
    video: bool,
    /// Ticks per second; not 0.
    timescale: u32,
    /// The sample duration and flags of a fragment that gives none (`trex`).
    duration: u32,
    flags: u32,
}

/// What a player needs before any fragment.
#[derive(Debug, PartialEq)]
pub struct Init {
    pub bytes: Vec<u8>,
    tracks: Vec<Track>,
}

/// A track's part of a fragment: where its time is written, and what it is.
#[derive(Debug, Clone, PartialEq)]
struct Timing {
    /// Index into `Init::tracks`.
    track: usize,
    /// The time's place in the fragment, and whether it takes 8 bytes.
    at: usize,
    wide: bool,
    start: u64,
    duration: u64,
}

/// A `moof` and its `mdat`.
#[derive(Debug, Clone, PartialEq)]
pub struct Fragment {
    pub bytes: Vec<u8>,
    /// Starts with a video key frame: a player can start here.
    pub key: bool,
    timings: Vec<Timing>,
}

#[derive(Debug, PartialEq)]
pub enum Part {
    Init(Arc<Init>),
    Fragment(Fragment),
    /// A fragment that makes no sense: what follows can't be played before
    /// the next key frame.
    Damaged,
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    let bytes = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    let bytes = b.get(at..at.checked_add(8)?)?;
    Some(u64::from_be_bytes(bytes.try_into().ok()?))
}

/// The boxes in `data[within]`, as their kind and where their contents lie;
/// None when they do not fill it exactly. (Sizes of 0, "to the end", and 1,
/// "64 bits follow", are for files: no stream sends them.)
fn boxes(data: &[u8], within: Range<usize>) -> Option<Vec<([u8; 4], Range<usize>)>> {
    let mut found = Vec::new();
    let mut at = within.start;
    while at < within.end {
        let size = usize::try_from(u32_at(data, at)?).ok()?;
        let end = at.checked_add(size)?;
        if size < 8 || end > within.end {
            return None;
        }
        found.push((data.get(at + 4..at + 8)?.try_into().ok()?, at + 8..end));
        at = end;
    }
    Some(found)
}

fn child(data: &[u8], within: Range<usize>, kind: [u8; 4]) -> Option<Range<usize>> {
    boxes(data, within)?
        .into_iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, r)| r)
}

fn track(data: &[u8], trak: Range<usize>) -> Option<Track> {
    let tkhd = child(data, trak.clone(), *b"tkhd")?;
    let mdia = child(data, trak, *b"mdia")?;
    let mdhd = child(data, mdia.clone(), *b"mdhd")?;
    let hdlr = child(data, mdia, *b"hdlr")?;
    // Version 1 boxes keep two 64-bit dates before what is wanted.
    let after_dates = |r: &Range<usize>| {
        let wide = *data.get(r.start)? == 1;
        Some(r.start + if wide { 20 } else { 12 })
    };
    let (id_at, scale_at) = (after_dates(&tkhd)?, after_dates(&mdhd)?);
    if id_at + 4 > tkhd.end || scale_at + 4 > mdhd.end || hdlr.len() < 12 {
        return None;
    }
    Some(Track {
        id: u32_at(data, id_at)?,
        video: data.get(hdlr.start + 8..hdlr.start + 12)? == b"vide",
        timescale: u32_at(data, scale_at).filter(|s| *s > 0)?,
        duration: 0,
        flags: 0,
    })
}

impl Init {
    /// `bytes` is the stream up to its first fragment. None unless it
    /// describes one video track, and maybe others.
    fn parse(bytes: Vec<u8>) -> Option<Self> {
        let moov = child(&bytes, 0..bytes.len(), *b"moov")?;
        let inside = boxes(&bytes, moov)?;
        let mut tracks = Vec::new();
        for (_, r) in inside.iter().filter(|(k, _)| k == b"trak") {
            tracks.push(track(&bytes, r.clone())?);
        }
        let videos = tracks.iter().filter(|t| t.video).count();
        if videos != 1 || tracks.len() > MAX_TRACKS {
            return None;
        }
        let (_, mvex) = inside.iter().find(|(k, _)| k == b"mvex")?;
        for (_, r) in boxes(&bytes, mvex.clone())?
            .iter()
            .filter(|(k, r)| k == b"trex" && r.len() >= 24)
        {
            let id = u32_at(&bytes, r.start + 4)?;
            if let Some(t) = tracks.iter_mut().find(|t| t.id == id) {
                t.duration = u32_at(&bytes, r.start + 12)?;
                t.flags = u32_at(&bytes, r.start + 20)?;
            }
        }
        Some(Self { bytes, tracks })
    }

    /// Ticks of `track`'s clock as seconds.
    fn seconds(&self, track: usize, ticks: u64) -> f64 {
        #[allow(clippy::cast_precision_loss)] // Exact for centuries.
        let ticks = ticks as f64;
        ticks / self.tracks.get(track).map_or(1.0, |t| t.timescale.into())
    }
}

/// `sample_is_non_sync_sample`: not a key frame.
const NOT_SYNC: u32 = 0x1_0000;

/// One track's part (`traf`) of a fragment, and whether it starts with a
/// key frame.
fn timing(init: &Init, data: &[u8], traf: Range<usize>) -> Option<(Timing, bool)> {
    let inside = boxes(data, traf)?;
    let (_, tfhd) = inside.iter().find(|(k, _)| k == b"tfhd")?;
    let (_, tfdt) = inside.iter().find(|(k, _)| k == b"tfdt")?;
    let header = data.get(tfhd.clone())?;
    let has = u32_at(header, 0)?;
    let id = u32_at(header, 4)?;
    let track = init.tracks.iter().position(|t| t.id == id)?;
    let defaults = init.tracks.get(track)?;
    // Offsets from the start of the stream don't survive moving it.
    if has & 0x1 != 0 {
        return None;
    }
    let mut at = 8 + if has & 0x2 != 0 { 4 } else { 0 };
    let mut next = |flag: u32| {
        if has & flag == 0 {
            return Some(None);
        }
        at += 4;
        u32_at(header, at - 4).map(Some)
    };
    let duration = next(0x8)?.unwrap_or(defaults.duration);
    next(0x10)?;
    let flags = next(0x20)?.unwrap_or(defaults.flags);

    let mut total: u64 = 0;
    let mut first_flags = None;
    for (_, r) in inside.iter().filter(|(k, _)| k == b"trun") {
        let run = data.get(r.clone())?;
        let has = u32_at(run, 0)?;
        let count = usize::try_from(u32_at(run, 4)?).ok()?;
        if count > MAX_SAMPLES {
            return None;
        }
        let mut at = 8 + if has & 0x1 != 0 { 4 } else { 0 };
        let mut flags = flags;
        if has & 0x4 != 0 {
            flags = u32_at(run, at)?;
            at += 4;
        }
        // Each sample: duration, size, flags, composition offset.
        let fields = |mask: u32| usize::try_from((has & mask).count_ones()).unwrap_or(0) * 4;
        let step = fields(0xF00);
        if run.len() < at.checked_add(step.checked_mul(count)?)? {
            return None;
        }
        if count > 0 && first_flags.is_none() {
            first_flags = Some(if has & 0x404 == 0x400 {
                u32_at(run, at + fields(0x300))?
            } else {
                flags
            });
        }
        if has & 0x100 != 0 {
            for i in 0..count {
                total = total.checked_add(u32_at(run, at + i * step)?.into())?;
            }
        } else {
            total = total.checked_add(u64::from(duration) * u64::try_from(count).ok()?)?;
        }
    }
    let wide = *data.get(tfdt.start)? == 1;
    let at = tfdt.start + 4;
    if at + if wide { 8 } else { 4 } > tfdt.end {
        return None;
    }
    let start = if wide {
        u64_at(data, at)?
    } else {
        u32_at(data, at)?.into()
    };
    let timing = Timing {
        track,
        at,
        wide,
        start,
        duration: total,
    };
    Some((timing, first_flags? & NOT_SYNC == 0))
}

impl Fragment {
    /// `bytes` is a `moof` of `moof` bytes, then its `mdat`.
    fn parse(init: &Init, bytes: Vec<u8>, moof: usize) -> Option<Self> {
        let mut key = false;
        let mut timings = Vec::new();
        for (_, r) in boxes(&bytes, 8..moof)?
            .into_iter()
            .filter(|(k, _)| k == b"traf")
        {
            let (t, sync) = timing(init, &bytes, r)?;
            key |= sync && init.tracks.get(t.track)?.video;
            timings.push(t);
        }
        (!timings.is_empty() && timings.len() <= MAX_TRACKS).then_some(Self {
            bytes,
            key,
            timings,
        })
    }

    /// Where its video starts and ends, in seconds; None without video.
    pub fn video(&self, init: &Init) -> Option<(f64, f64)> {
        let t = self
            .timings
            .iter()
            .find(|t| init.tracks.get(t.track).is_some_and(|t| t.video))?;
        Some((
            init.seconds(t.track, t.start),
            init.seconds(t.track, t.start.saturating_add(t.duration)),
        ))
    }

    /// Its video starts about where the last ended.
    pub fn follows(&self, init: &Init, end: f64) -> bool {
        self.video(init)
            .is_none_or(|(start, _)| (start - end).abs() <= MAX_JUMP)
    }
}

/// Splits a stream, given in pieces of any size, into its parts.
#[derive(Default)]
pub struct Reader {
    buf: Vec<u8>,
    init: Option<Arc<Init>>,
    /// What came before the `moov`: the `ftyp`.
    head: Vec<u8>,
    /// A `moof` waiting for its `mdat`.
    moof: Option<Vec<u8>>,
}

impl Reader {
    /// For fragments whose init segment is known.
    pub fn after(init: Arc<Init>) -> Self {
        Self {
            init: Some(init),
            ..Self::default()
        }
    }

    /// Take the next piece of the stream, handing on each part completed.
    /// An error is final: there is no finding the next box after it.
    pub fn feed(&mut self, data: &[u8], mut part: impl FnMut(Part)) -> Result<(), &'static str> {
        self.buf.extend_from_slice(data);
        let mut at = 0;
        while let Some(size) = u32_at(&self.buf, at) {
            let size = usize::try_from(size).unwrap_or(usize::MAX);
            if !(8..=MAX_BOX).contains(&size) {
                return Err("not fragmented MP4, or damaged");
            }
            let Some(whole) = self.buf.get(at..at + size) else {
                break;
            };
            let (kind, whole) = (whole.get(4..8).unwrap_or_default().to_vec(), whole.to_vec());
            at += size;
            if let Some(p) = self.take(&kind, whole)? {
                part(p);
            }
        }
        self.buf.drain(..at);
        // Give back what one large frame needed.
        if self.buf.capacity() > (256 << 10) && self.buf.len() < (64 << 10) {
            self.buf.shrink_to(64 << 10);
        }
        Ok(())
    }

    fn take(&mut self, kind: &[u8], whole: Vec<u8>) -> Result<Option<Part>, &'static str> {
        match kind {
            b"ftyp" => {
                if whole.len() > MAX_INIT {
                    return Err("an oversized header");
                }
                self.head = whole;
                Ok(None)
            }
            b"moov" => {
                if whole.len() > MAX_INIT {
                    return Err("an oversized header");
                }
                let mut bytes = std::mem::take(&mut self.head);
                bytes.extend(whole);
                let init = Init::parse(bytes).ok_or("no video track in the stream")?;
                let init = Arc::new(init);
                self.init = Some(init.clone());
                self.moof = None;
                Ok(Some(Part::Init(init)))
            }
            b"moof" => Ok(self.moof.replace(whole).map(|_| Part::Damaged)),
            b"mdat" => {
                let (Some(init), Some(mut bytes)) = (&self.init, self.moof.take()) else {
                    return Ok(Some(Part::Damaged));
                };
                let moof = bytes.len();
                bytes.extend(whole);
                Ok(Some(
                    Fragment::parse(init, bytes, moof).map_or(Part::Damaged, Part::Fragment),
                ))
            }
            // styp, sidx, free, emsg...: nothing a player needs.
            _ => Ok(None),
        }
    }
}

/// Moves fragments cut from the middle of a stream to a timeline of their
/// own, starting at 0.
#[derive(Default)]
pub struct Rebase {
    /// Seconds to take off each time; None until the first fragment.
    shift: Option<f64>,
    /// What `shift` is in each track's ticks.
    ticks: [Option<i64>; MAX_TRACKS],
    /// Where the video written so far ends.
    pub end: f64,
}

impl Rebase {
    /// The next fragment is from another timeline: put it `at` seconds, or
    /// where the last ended if that is later.
    pub fn restart(&mut self, at: f64) {
        self.shift = None;
        self.ticks = [None; MAX_TRACKS];
        self.end = self.end.max(at);
    }

    /// Rewrite the fragment's times; false when it does not belong (and
    /// should be left out). The first must have video.
    pub fn apply(&mut self, init: &Init, f: &mut Fragment) -> bool {
        let shift = match (self.shift, f.video(init)) {
            (Some(s), _) => s,
            (None, Some((start, _))) => *self.shift.insert(start - self.end),
            (None, None) => return false,
        };
        let mut moved = Vec::with_capacity(f.timings.len());
        for t in &f.timings {
            let (Some(track), Some(ticks)) =
                (init.tracks.get(t.track), self.ticks.get_mut(t.track))
            else {
                return false;
            };
            #[allow(clippy::cast_possible_truncation)] // Saturates.
            let by = *ticks.get_or_insert((shift * f64::from(track.timescale)).round() as i64);
            // Sound may start a moment before the picture.
            let to = u64::try_from((i128::from(t.start) - i128::from(by)).max(0));
            match to {
                Ok(to)
                    if (init.seconds(t.track, to) - self.end).abs() <= MAX_JUMP
                        && (t.wide || u32::try_from(to).is_ok()) =>
                {
                    moved.push(to);
                }
                _ => return false,
            }
        }
        for (t, to) in f.timings.iter_mut().zip(moved) {
            t.start = to;
            let bytes = to.to_be_bytes();
            let bytes = if t.wide { &bytes[..] } else { &bytes[4..] };
            if let Some(slot) = f.bytes.get_mut(t.at..t.at + bytes.len()) {
                slot.copy_from_slice(bytes);
            }
        }
        if let Some((_, end)) = f.video(init) {
            self.end = self.end.max(end);
        }
        true
    }
}

/// Streams made by hand, for the tests here, in `preroll` and in `fuzz`.
#[cfg(test)]
pub mod sample {
    fn boxed(kind: [u8; 4], parts: &[&[u8]]) -> Vec<u8> {
        let body = parts.concat();
        let mut b = u32::try_from(body.len() + 8)
            .unwrap()
            .to_be_bytes()
            .to_vec();
        b.extend(kind);
        b.extend(body);
        b
    }

    fn trak(id: u32, handler: [u8; 4], timescale: u32) -> Vec<u8> {
        let tkhd = boxed(*b"tkhd", &[&[0; 12], &id.to_be_bytes(), &[0; 60]]);
        let mdhd = boxed(*b"mdhd", &[&[0; 12], &timescale.to_be_bytes(), &[0; 8]]);
        let hdlr = boxed(*b"hdlr", &[&[0; 8], &handler, &[0; 13]]);
        boxed(*b"trak", &[&tkhd, &boxed(*b"mdia", &[&mdhd, &hdlr])])
    }

    /// Video (track 1, 90 kHz) and sound (track 2, 16 kHz); `mark` tells
    /// one init segment from another.
    pub fn init(mark: u8) -> Vec<u8> {
        let trex = |id: u32| boxed(*b"trex", &[&[0; 4], &id.to_be_bytes(), &[0; 16]]);
        let moov = boxed(
            *b"moov",
            &[
                &boxed(*b"mvhd", &[&[mark; 100]]),
                &trak(1, *b"vide", 90000),
                &trak(2, *b"soun", 16000),
                &boxed(*b"mvex", &[&trex(1), &trex(2)]),
            ],
        );
        [boxed(*b"ftyp", &[b"iso5\0\0\0\0"]), moov].concat()
    }

    /// One sample, laid out as go2rtc does.
    pub fn frame(track: u32, start: u64, duration: u32, flags: u32, data: &[u8]) -> Vec<u8> {
        let size = u32::try_from(data.len()).unwrap();
        let tfhd = boxed(
            *b"tfhd",
            &[
                &0x0002_0038_u32.to_be_bytes(),
                &track.to_be_bytes(),
                &duration.to_be_bytes(),
                &size.to_be_bytes(),
                &flags.to_be_bytes(),
            ],
        );
        let tfdt = boxed(*b"tfdt", &[&[1, 0, 0, 0], &start.to_be_bytes()]);
        let trun = boxed(*b"trun", &[&[0, 0, 0, 1], &1_u32.to_be_bytes(), &[0; 4]]);
        let traf = boxed(*b"traf", &[&tfhd, &tfdt, &trun]);
        let moof = boxed(*b"moof", &[&boxed(*b"mfhd", &[&[0; 8]]), &traf]);
        [moof, boxed(*b"mdat", &[data])].concat()
    }

    pub const KEY: u32 = 0x200_0000;
    pub const DELTA: u32 = 0x101_0000;

    /// Video frame `n` at 10 a second, a key frame every second, `size`
    /// bytes, its number written through it.
    pub fn video(n: u64, size: usize) -> Vec<u8> {
        let flags = if n.is_multiple_of(10) { KEY } else { DELTA };
        frame(1, n * 9000, 9000, flags, &vec![n.to_le_bytes()[0]; size])
    }

    /// A `trun` with every field, whose first sample has `first` for flags.
    pub fn full(start: u32, first: u32) -> Vec<u8> {
        let tfhd = boxed(
            *b"tfhd",
            &[&0x0002_0000_u32.to_be_bytes(), &1_u32.to_be_bytes()],
        );
        let tfdt = boxed(*b"tfdt", &[&[0; 4], &start.to_be_bytes()]);
        let sample = |flags: u32| [3000, 1, flags, 0].map(u32::to_be_bytes).concat();
        let trun = boxed(
            *b"trun",
            &[
                &0xF01_u32.to_be_bytes(),
                &2_u32.to_be_bytes(),
                &[0; 4],
                &sample(first),
                &sample(DELTA),
            ],
        );
        let traf = boxed(*b"traf", &[&tfhd, &tfdt, &trun]);
        [boxed(*b"moof", &[&traf]), boxed(*b"mdat", &[b"ab"])].concat()
    }
}

#[cfg(test)]
mod tests {
    use super::sample::{frame, full, init, video, DELTA, KEY};
    use super::*;

    fn parts(chunks: &[&[u8]]) -> Result<Vec<Part>, &'static str> {
        let mut reader = Reader::default();
        let mut out = Vec::new();
        for c in chunks {
            reader.feed(c, |p| out.push(p))?;
        }
        Ok(out)
    }

    fn fragment(bytes: &[u8]) -> Option<Fragment> {
        match parts(&[&init(0), bytes]).unwrap().pop() {
            Some(Part::Fragment(f)) => Some(f),
            _ => None,
        }
    }

    #[test]
    fn splits_a_stream_wherever_it_is_cut() {
        let stream = [
            init(0),
            video(0, 50),
            frame(2, 0, 1024, KEY, b"sound"),
            video(1, 20),
        ]
        .concat();
        let whole = parts(&[&stream]).unwrap();
        assert_eq!(whole.len(), 4);
        for size in [1, 7, 100, 1000] {
            let pieces: Vec<&[u8]> = stream.chunks(size).collect();
            assert_eq!(parts(&pieces).unwrap(), whole);
        }
        let keys: Vec<bool> = whole
            .iter()
            .filter_map(|p| match p {
                Part::Fragment(f) => Some(f.key),
                _ => None,
            })
            .collect();
        // Sound is all sync samples, but no place to start.
        assert_eq!(keys, [true, false, false]);
    }

    #[test]
    fn key_frames_by_each_kind_of_flag() {
        assert!(fragment(&full(0, KEY)).unwrap().key);
        assert!(!fragment(&full(0, DELTA)).unwrap().key);
        let f = fragment(&full(90000, KEY)).unwrap();
        let (_, first) = (0, parts(&[&init(0)]).unwrap().pop());
        let Some(Part::Init(i)) = first else {
            panic!("no init")
        };
        let (start, end) = f.video(&i).unwrap();
        assert!((start - 1.0).abs() < 1e-9 && (end - 1.0 - 6000.0 / 90000.0).abs() < 1e-9);
    }

    #[test]
    fn refuses_what_is_not_a_stream() {
        assert!(parts(&[b"<html>not video</html>"]).is_err());
        // Sizes of 0, 1 (64 bits) and 4 GB.
        for size in [0_u32, 1, 7, u32::MAX] {
            let bad = [&size.to_be_bytes()[..], b"mdat", &[0; 16]].concat();
            assert!(parts(&[&init(0), &bad]).is_err(), "{size}");
        }
        // A moov without video.
        assert!(parts(&[&[&8_u32.to_be_bytes()[..], b"moov"].concat()]).is_err());
    }

    #[test]
    fn marks_damaged_fragments_and_carries_on() {
        let good = video(1, 5);
        // An unknown track, a moof with no mdat, an mdat with no moof.
        let mdat = good.len() - 13;
        let cases = [
            frame(9, 0, 1, KEY, b"x"),
            [&good[..mdat], &good[..]].concat(),
            good[mdat..].to_vec(),
        ];
        for bad in cases {
            let all = parts(&[&init(0), &bad, &good]).unwrap();
            assert!(all.contains(&Part::Damaged));
            assert!(matches!(all.last(), Some(Part::Fragment(_))));
        }
        // A trun that claims four billion samples.
        let mut lying = video(0, 5);
        let at = lying.windows(4).position(|w| w == b"trun").unwrap() + 8;
        lying[at..at + 4].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(fragment(&lying).is_none());
    }

    #[test]
    fn moves_times_to_start_at_zero() {
        let Some(Part::Init(i)) = parts(&[&init(0)]).unwrap().pop() else {
            panic!("no init")
        };
        let mut r = Rebase::default();
        let mut at = |bytes: Vec<u8>| {
            let mut f = fragment(&bytes).unwrap();
            let ok = r.apply(&i, &mut f);
            // What was written reads back the same.
            let again = fragment(&f.bytes).unwrap();
            assert_eq!(again.timings, f.timings);
            ok.then(|| i.seconds(f.timings[0].track, f.timings[0].start))
        };
        // Sound can't come first.
        assert_eq!(at(frame(2, 160_000, 1024, KEY, b"s")), None);
        assert_eq!(at(video(100, 5)), Some(0.0));
        assert_eq!(at(frame(2, 159_000, 1024, KEY, b"s")), Some(0.0));
        assert_eq!(at(frame(2, 161_600, 1024, KEY, b"s")), Some(0.1));
        assert_eq!(at(video(101, 5)), Some(0.1));
        // Far off either way: not part of this.
        assert_eq!(at(video(900, 5)), None);
        assert_eq!(at(frame(1, u64::MAX, 9000, KEY, b"v")), None);
        assert_eq!(at(video(102, 5)), Some(0.2));
        // A new timeline goes on after a gap.
        r.restart(2.0);
        let mut f = fragment(&video(0, 5)).unwrap();
        assert!(r.apply(&i, &mut f));
        assert!((f.video(&i).unwrap().0 - 2.0).abs() < 1e-9);
    }
}
