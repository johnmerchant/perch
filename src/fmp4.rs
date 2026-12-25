use std::num::NonZeroU32;
use std::ops::Range;
use std::sync::Arc;

pub const MAX_BOX_BYTES: usize = 8 << 20;
const MAX_INIT_BYTES: usize = 256 << 10;
const MAX_TRACKS: usize = 8;
const BOX_HEADER_BYTES: usize = 8;
const MAX_SAMPLES_PER_RUN: usize = 1 << 16;
const MAX_JUMP_SECONDS: f64 = 5.0;

#[derive(Debug, Clone, PartialEq)]
struct Track {
    id: u32,
    video: bool,
    ticks_per_second: NonZeroU32,
    default_duration: u32,
    default_flags: u32,
    codec_description: Option<Range<usize>>,
}

#[derive(Debug, PartialEq)]
pub struct Init {
    pub bytes: Vec<u8>,
    tracks: Vec<Track>,
}

#[derive(Debug, Clone, PartialEq)]
struct Timing {
    track: usize,
    time_at: usize,
    time_in_8_bytes: bool,
    start: u64,
    duration: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fragment {
    pub bytes: Vec<u8>,
    pub key: bool,
    timings: Vec<Timing>,
}

#[derive(Debug, PartialEq)]
pub enum Part {
    Init(Arc<Init>),
    Fragment(Fragment),
    Damaged,
}

pub fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    let bytes = b.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes(bytes.try_into().ok()?))
}

pub fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    let bytes = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    let bytes = b.get(at..at.checked_add(8)?)?;
    Some(u64::from_be_bytes(bytes.try_into().ok()?))
}

pub fn boxes(data: &[u8], within: Range<usize>) -> Option<Vec<([u8; 4], Range<usize>)>> {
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

pub fn child(data: &[u8], within: Range<usize>, kind: [u8; 4]) -> Option<Range<usize>> {
    boxes(data, within)?
        .into_iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, r)| r)
}

fn track(data: &[u8], trak: Range<usize>) -> Option<Track> {
    let tkhd = child(data, trak.clone(), *b"tkhd")?;
    let mdia = child(data, trak, *b"mdia")?;
    let mdhd = child(data, mdia.clone(), *b"mdhd")?;
    let hdlr = child(data, mdia.clone(), *b"hdlr")?;
    let codec_description = child(data, mdia, *b"minf")
        .and_then(|minf| child(data, minf, *b"stbl"))
        .and_then(|stbl| child(data, stbl, *b"stsd"));
    let after_dates = |r: &Range<usize>| {
        let dates_in_8_bytes = *data.get(r.start)? == 1;
        Some(r.start + if dates_in_8_bytes { 20 } else { 12 })
    };
    let (id_at, scale_at) = (after_dates(&tkhd)?, after_dates(&mdhd)?);
    if id_at + 4 > tkhd.end || scale_at + 4 > mdhd.end || hdlr.len() < 12 {
        return None;
    }
    Some(Track {
        id: u32_at(data, id_at)?,
        video: data.get(hdlr.start + 8..hdlr.start + 12)? == b"vide",
        ticks_per_second: u32_at(data, scale_at).and_then(NonZeroU32::new)?,
        default_duration: 0,
        default_flags: 0,
        codec_description,
    })
}

impl Init {
    fn with_one_video_track(bytes: Vec<u8>) -> Option<Self> {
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
                t.default_duration = u32_at(&bytes, r.start + 12)?;
                t.default_flags = u32_at(&bytes, r.start + 20)?;
            }
        }
        Some(Self { bytes, tracks })
    }

    pub fn codec_descriptions(&self) -> impl Iterator<Item = Option<Range<usize>>> + '_ {
        self.tracks.iter().map(|t| t.codec_description.clone())
    }

    pub fn is_video(&self, track: usize) -> bool {
        self.tracks.get(track).is_some_and(|t| t.video)
    }

    fn seconds(&self, track: usize, ticks: u64) -> f64 {
        #[allow(clippy::cast_precision_loss, reason = "exact for centuries")]
        let ticks = ticks as f64;
        ticks
            / self
                .tracks
                .get(track)
                .map_or(1.0, |t| t.ticks_per_second.get().into())
    }
}

const NON_SYNC_SAMPLE: u32 = 0x1_0000;

#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub track: usize,
    pub data: Range<usize>,
    pub shown_at_seconds: f64,
    pub key: bool,
}

struct SampleDefaults {
    track: usize,
    duration: u32,
    size: u32,
    flags: u32,
}

impl SampleDefaults {
    fn parse(init: &Init, header: &[u8]) -> Option<Self> {
        let has = u32_at(header, 0)?;
        let id = u32_at(header, 4)?;
        let track = init.tracks.iter().position(|t| t.id == id)?;
        let defaults = init.tracks.get(track)?;
        let offsets_are_from_stream_start = has & 0x1 != 0;
        if offsets_are_from_stream_start {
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
        Some(Self {
            track,
            duration: next(0x8)?.unwrap_or(defaults.default_duration),
            size: next(0x10)?.unwrap_or(0),
            flags: next(0x20)?.unwrap_or(defaults.default_flags),
        })
    }
}

struct RunSample {
    duration: u32,
    size: u32,
    flags: u32,
    ticks_from_decoding_to_showing: i32,
}

struct Run {
    first_sample_at: Option<u32>,
    samples: Vec<RunSample>,
}

fn parse_run(defaults: &SampleDefaults, run: &[u8]) -> Option<Run> {
    let has = u32_at(run, 0)?;
    let count = usize::try_from(u32_at(run, 4)?).ok()?;
    if count > MAX_SAMPLES_PER_RUN {
        return None;
    }
    let mut at = 8;
    let mut next = |flag: u32| {
        if has & flag == 0 {
            return Some(None);
        }
        at += 4;
        u32_at(run, at - 4).map(Some)
    };
    let first_sample_at = next(0x1)?;
    let first_flags = next(0x4)?;
    let fields = usize::try_from((has & 0xF00).count_ones()).ok()?;
    if run.len() < at.checked_add((fields * 4).checked_mul(count)?)? {
        return None;
    }
    let mut next = |flag: u32| {
        if has & flag == 0 {
            return Some(None);
        }
        at += 4;
        u32_at(run, at - 4).map(Some)
    };
    let mut samples = Vec::with_capacity(count);
    for i in 0..count {
        samples.push(RunSample {
            duration: next(0x100)?.unwrap_or(defaults.duration),
            size: next(0x200)?.unwrap_or(defaults.size),
            flags: next(0x400)?
                .or(first_flags.filter(|_| i == 0))
                .unwrap_or(defaults.flags),
            ticks_from_decoding_to_showing: next(0x800)?.unwrap_or(0).cast_signed(),
        });
    }
    Some(Run {
        first_sample_at,
        samples,
    })
}

fn timing(init: &Init, data: &[u8], traf: Range<usize>) -> Option<(Timing, bool)> {
    let inside = boxes(data, traf)?;
    let (_, tfhd) = inside.iter().find(|(k, _)| k == b"tfhd")?;
    let (_, tfdt) = inside.iter().find(|(k, _)| k == b"tfdt")?;
    let defaults = SampleDefaults::parse(init, data.get(tfhd.clone())?)?;
    let mut total: u64 = 0;
    let mut first_flags = None;
    for (_, r) in inside.iter().filter(|(k, _)| k == b"trun") {
        for e in parse_run(&defaults, data.get(r.clone())?)?.samples {
            total = total.checked_add(e.duration.into())?;
            first_flags.get_or_insert(e.flags);
        }
    }
    let time_in_8_bytes = *data.get(tfdt.start)? == 1;
    let time_at = tfdt.start + 4;
    if time_at + if time_in_8_bytes { 8 } else { 4 } > tfdt.end {
        return None;
    }
    let start = if time_in_8_bytes {
        u64_at(data, time_at)?
    } else {
        u32_at(data, time_at)?.into()
    };
    let timing = Timing {
        track: defaults.track,
        time_at,
        time_in_8_bytes,
        start,
        duration: total,
    };
    let starts_with_a_sync_sample = first_flags? & NON_SYNC_SAMPLE == 0;
    Some((timing, starts_with_a_sync_sample))
}

impl Fragment {
    fn parse(init: &Init, bytes: Vec<u8>, moof_len: usize) -> Option<Self> {
        let mut key = false;
        let mut timings = Vec::new();
        for (_, r) in boxes(&bytes, BOX_HEADER_BYTES..moof_len)?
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

    pub fn samples(&self, init: &Init) -> Vec<Sample> {
        self.read_samples(init).unwrap_or_default()
    }

    fn read_samples(&self, init: &Init) -> Option<Vec<Sample>> {
        let data = &self.bytes;
        let moof_len = usize::try_from(u32_at(data, 0)?).ok()?;
        let trafs = boxes(data, BOX_HEADER_BYTES..moof_len)?
            .into_iter()
            .filter(|(k, _)| k == b"traf");
        let mut samples = Vec::new();
        let mdat_contents = moof_len + BOX_HEADER_BYTES;
        let mut at = mdat_contents;
        for ((_, traf), t) in trafs.zip(&self.timings) {
            let inside = boxes(data, traf)?;
            let (_, tfhd) = inside.iter().find(|(k, _)| k == b"tfhd")?;
            let defaults = SampleDefaults::parse(init, data.get(tfhd.clone())?)?;
            let mut ticks = t.start;
            for (_, r) in inside.iter().filter(|(k, _)| k == b"trun") {
                let run = parse_run(&defaults, data.get(r.clone())?)?;
                if let Some(first) = run.first_sample_at {
                    at = usize::try_from(first).ok()?;
                }
                for e in run.samples {
                    let to = at.checked_add(usize::try_from(e.size).ok()?)?;
                    if at >= mdat_contents && to <= data.len() {
                        samples.push(Sample {
                            track: t.track,
                            data: at..to,
                            shown_at_seconds: init.seconds(
                                t.track,
                                ticks
                                    .saturating_add_signed(e.ticks_from_decoding_to_showing.into()),
                            ),
                            key: e.flags & NON_SYNC_SAMPLE == 0,
                        });
                    }
                    at = to;
                    ticks = ticks.saturating_add(e.duration.into());
                }
            }
        }
        Some(samples)
    }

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

    pub fn follows(&self, init: &Init, end: f64) -> bool {
        self.video(init)
            .is_none_or(|(start, _)| (start - end).abs() <= MAX_JUMP_SECONDS)
    }
}

#[derive(Default)]
pub struct Reader {
    buf: Vec<u8>,
    init: Option<Arc<Init>>,
    ftyp: Vec<u8>,
    moof_without_mdat: Option<Vec<u8>>,
}

impl Reader {
    pub fn after(init: Arc<Init>) -> Self {
        Self {
            init: Some(init),
            ..Self::default()
        }
    }

    pub fn feed(&mut self, data: &[u8], mut part: impl FnMut(Part)) -> Result<(), &'static str> {
        self.buf.extend_from_slice(data);
        let mut at = 0;
        while let Some(size) = u32_at(&self.buf, at) {
            let size = usize::try_from(size).unwrap_or(usize::MAX);
            if !(8..=MAX_BOX_BYTES).contains(&size) {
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
        self.give_back_what_one_large_frame_needed();
        Ok(())
    }

    fn give_back_what_one_large_frame_needed(&mut self) {
        if self.buf.capacity() > (256 << 10) && self.buf.len() < (64 << 10) {
            self.buf.shrink_to(64 << 10);
        }
    }

    fn take(&mut self, kind: &[u8], whole: Vec<u8>) -> Result<Option<Part>, &'static str> {
        match kind {
            b"ftyp" => {
                if whole.len() > MAX_INIT_BYTES {
                    return Err("an oversized header");
                }
                self.ftyp = whole;
                Ok(None)
            }
            b"moov" => {
                if whole.len() > MAX_INIT_BYTES {
                    return Err("an oversized header");
                }
                let mut bytes = std::mem::take(&mut self.ftyp);
                bytes.extend(whole);
                let init =
                    Init::with_one_video_track(bytes).ok_or("no video track in the stream")?;
                let init = Arc::new(init);
                self.init = Some(init.clone());
                self.moof_without_mdat = None;
                Ok(Some(Part::Init(init)))
            }
            b"moof" => Ok(self.moof_without_mdat.replace(whole).map(|_| Part::Damaged)),
            b"mdat" => {
                let (Some(init), Some(mut bytes)) = (&self.init, self.moof_without_mdat.take())
                else {
                    return Ok(Some(Part::Damaged));
                };
                let moof_len = bytes.len();
                bytes.extend(whole);
                Ok(Some(
                    Fragment::parse(init, bytes, moof_len).map_or(Part::Damaged, Part::Fragment),
                ))
            }
            _not_needed_to_play => Ok(None),
        }
    }
}

#[derive(Default)]
pub struct Rebase {
    shift_seconds: Option<f64>,
    shift_ticks: [Option<i64>; MAX_TRACKS],
    end_seconds: f64,
}

impl Rebase {
    pub fn restart(&mut self, at_seconds: f64) {
        self.shift_seconds = None;
        self.shift_ticks = [None; MAX_TRACKS];
        self.end_seconds = self.end_seconds.max(at_seconds);
    }

    pub fn apply(&mut self, init: &Init, f: &mut Fragment) -> bool {
        let shift = match (self.shift_seconds, f.video(init)) {
            (Some(s), _) => s,
            (None, Some((start, _))) => *self.shift_seconds.insert(start - self.end_seconds),
            (None, None) => return false,
        };
        let mut moved = Vec::with_capacity(f.timings.len());
        for t in &f.timings {
            let (Some(track), Some(ticks)) =
                (init.tracks.get(t.track), self.shift_ticks.get_mut(t.track))
            else {
                return false;
            };
            #[allow(clippy::cast_possible_truncation, reason = "saturates")]
            let by = *ticks
                .get_or_insert((shift * f64::from(track.ticks_per_second.get())).round() as i64);
            let to = u64::try_from((i128::from(t.start) - i128::from(by)).max(0));
            match to {
                Ok(to)
                    if (init.seconds(t.track, to) - self.end_seconds).abs() <= MAX_JUMP_SECONDS
                        && (t.time_in_8_bytes || u32::try_from(to).is_ok()) =>
                {
                    moved.push(to);
                }
                _ => return false,
            }
        }
        for (t, to) in f.timings.iter_mut().zip(moved) {
            t.start = to;
            let bytes = to.to_be_bytes();
            let bytes = if t.time_in_8_bytes {
                &bytes[..]
            } else {
                &bytes[4..]
            };
            if let Some(slot) = f.bytes.get_mut(t.time_at..t.time_at + bytes.len()) {
                slot.copy_from_slice(bytes);
            }
        }
        if let Some((_, end)) = f.video(init) {
            self.end_seconds = self.end_seconds.max(end);
        }
        true
    }
}

#[cfg(test)]
pub mod sample {
    const FRAME_MOOF_BYTES: u32 = 100;
    const MDAT_HEADER_BYTES: u32 = 8;
    const FRAME_DATA_AT: u32 = FRAME_MOOF_BYTES + MDAT_HEADER_BYTES;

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

    fn trak(id: u32, handler: [u8; 4], ticks_per_second: u32, entry: Vec<u8>) -> Vec<u8> {
        let tkhd = boxed(*b"tkhd", &[&[0; 12], &id.to_be_bytes(), &[0; 60]]);
        let mdhd = boxed(
            *b"mdhd",
            &[&[0; 12], &ticks_per_second.to_be_bytes(), &[0; 8]],
        );
        let hdlr = boxed(*b"hdlr", &[&[0; 8], &handler, &[0; 13]]);
        let stbl = boxed(*b"stbl", &[&boxed(*b"stsd", &[&[0; 7], &[1], &entry])]);
        let mdia = boxed(*b"mdia", &[&mdhd, &hdlr, &boxed(*b"minf", &[&stbl])]);
        boxed(*b"trak", &[&tkhd, &mdia])
    }

    fn picture(kind: [u8; 4]) -> Vec<u8> {
        let size = [640_u16, 360].map(u16::to_be_bytes).concat();
        let avcc = boxed(*b"avcC", &[&[1, 100, 0, 31]]);
        boxed(kind, &[&[0; 24], &size, &[0; 50], &avcc])
    }

    fn sound() -> Vec<u8> {
        let config = [&[5, 2, 0x14, 0x08][..]].concat();
        let decoder = [&[4, 17][..], &[0; 13], &config].concat();
        let esds = boxed(*b"esds", &[&[0; 4], &[3, 22, 0, 1, 0], &decoder]);
        let (channels, bits, hertz) = (1_u16, 16_u16, 16_000_u16);
        let about = [channels, bits, 0, 0, hertz, 0]
            .map(u16::to_be_bytes)
            .concat();
        boxed(*b"mp4a", &[&[0; 16], &about, &esds])
    }

    pub fn init(mark: u8) -> Vec<u8> {
        build(mark, *b"avc1")
    }

    pub fn init_with(video: [u8; 4]) -> Vec<u8> {
        build(0, video)
    }

    fn build(mark: u8, video: [u8; 4]) -> Vec<u8> {
        let trex = |id: u32| boxed(*b"trex", &[&[0; 4], &id.to_be_bytes(), &[0; 16]]);
        let moov = boxed(
            *b"moov",
            &[
                &boxed(*b"mvhd", &[&[mark; 100]]),
                &trak(1, *b"vide", 90000, picture(video)),
                &trak(2, *b"soun", 16000, sound()),
                &boxed(*b"mvex", &[&trex(1), &trex(2)]),
            ],
        );
        [boxed(*b"ftyp", &[b"iso5\0\0\0\0"]), moov].concat()
    }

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
        let place = FRAME_DATA_AT.to_be_bytes();
        let trun = boxed(*b"trun", &[&[0, 0, 0, 1], &1_u32.to_be_bytes(), &place]);
        let traf = boxed(*b"traf", &[&tfhd, &tfdt, &trun]);
        let moof = boxed(*b"moof", &[&boxed(*b"mfhd", &[&[0; 8]]), &traf]);
        [moof, boxed(*b"mdat", &[data])].concat()
    }

    pub const KEY: u32 = 0x200_0000;
    pub const DELTA: u32 = 0x101_0000;

    pub fn video(n: u64, size: usize) -> Vec<u8> {
        let flags = if n.is_multiple_of(10) { KEY } else { DELTA };
        frame(1, n * 9000, 9000, flags, &vec![n.to_le_bytes()[0]; size])
    }

    pub fn full(start: u32, first_flags: u32) -> Vec<u8> {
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
                &FRAME_DATA_AT.to_be_bytes(),
                &sample(first_flags),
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
        assert_eq!(keys, [true, false, false]);
    }

    #[test]
    fn sound_is_no_place_to_start_though_all_of_it_is_sync() {
        assert!(!fragment(&frame(2, 0, 1024, KEY, b"sound")).unwrap().key);
    }

    #[test]
    fn what_no_player_needs_is_skipped() {
        let styp = [&12_u32.to_be_bytes()[..], b"styp", &[0; 4]].concat();
        let all = parts(&[&init(0), &styp, &video(0, 5)]).unwrap();
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn a_large_frame_leaves_no_large_buffer() {
        let mut reader = Reader::default();
        let mut feed = |bytes: &[u8]| {
            reader.feed(bytes, |_| {}).unwrap();
            reader.buf.capacity()
        };
        feed(&init(0));
        let large = video(0, 1 << 20);
        let (most, last) = large.split_at(large.len() - 100);
        assert!(feed(most) > 1 << 20);
        assert!(feed(last) <= 256 << 10);
    }

    #[test]
    fn an_error_is_final() {
        let mut reader = Reader::default();
        assert!(reader.feed(&[0; 16], |_| {}).is_err());
        assert!(reader.feed(&init(0), |_| {}).is_err());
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
    fn finds_each_sample() {
        let Some(Part::Init(i)) = parts(&[&init(0)]).unwrap().pop() else {
            panic!("no init")
        };
        let samples = |bytes: &[u8]| {
            let f = fragment(bytes).unwrap();
            let of = |s: Sample| (f.bytes[s.data].to_vec(), s.shown_at_seconds, s.key);
            f.samples(&i).into_iter().map(of).collect::<Vec<_>>()
        };
        assert_eq!(
            samples(&frame(2, 8000, 1024, KEY, b"sound")),
            [(b"sound".to_vec(), 0.5, true)]
        );
        let sample = |d: &[u8], t: f64, key| (d.to_vec(), t, key);
        let of_a_run = samples(&full(90000, KEY));
        assert_eq!(
            of_a_run,
            [
                sample(b"a", 1.0, true),
                sample(b"b", 1.0 + 3000.0 / 90000.0, false)
            ]
        );
    }

    fn with_u32(mut bytes: Vec<u8>, kind: [u8; 4], after_kind: usize, value: u32) -> Vec<u8> {
        let at = bytes.windows(4).position(|w| w == kind).unwrap() + after_kind;
        bytes[at..at + 4].copy_from_slice(&value.to_be_bytes());
        bytes
    }

    #[test]
    fn a_sample_longer_than_its_fragment_is_left_out() {
        let Some(Part::Init(i)) = parts(&[&init(0)]).unwrap().pop() else {
            panic!("no init")
        };
        let lying = fragment(&with_u32(video(0, 5), *b"tfhd", 16, 500)).unwrap();
        assert_eq!(lying.samples(&i), []);
    }

    #[test]
    fn refuses_a_run_that_claims_four_billion_samples() {
        assert!(fragment(&with_u32(video(0, 5), *b"trun", 8, u32::MAX)).is_none());
    }

    #[test]
    fn refuses_offsets_from_the_start_of_the_stream() {
        assert!(fragment(&with_u32(video(0, 5), *b"tfhd", 4, 0x0002_0038)).is_some());
        assert!(fragment(&with_u32(video(0, 5), *b"tfhd", 4, 0x0002_0039)).is_none());
    }

    #[test]
    fn refuses_what_is_not_a_stream() {
        assert!(parts(&[b"<html>not video</html>"]).is_err());
        let no_video = [&8_u32.to_be_bytes()[..], b"moov"].concat();
        assert!(parts(&[&no_video]).is_err());
    }

    #[test]
    fn refuses_the_box_sizes_only_files_have() {
        let (to_the_end, in_64_bits) = (0, 1);
        for size in [to_the_end, in_64_bits, 7, u32::MAX] {
            let bad = [&size.to_be_bytes()[..], b"mdat", &[0; 16]].concat();
            assert!(parts(&[&init(0), &bad]).is_err(), "{size}");
        }
    }

    #[test]
    fn marks_damaged_fragments_and_carries_on() {
        let good = video(1, 5);
        let (moof, mdat) = good.split_at(good.len() - 13);
        let unknown_track = frame(9, 0, 1, KEY, b"x");
        let moof_with_no_mdat = moof.to_vec();
        let mdat_with_no_moof = mdat.to_vec();
        for bad in [unknown_track, moof_with_no_mdat, mdat_with_no_moof] {
            let all = parts(&[&init(0), &bad, &good]).unwrap();
            assert!(all.contains(&Part::Damaged));
            assert!(matches!(all.last(), Some(Part::Fragment(_))));
        }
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
            let read_back = fragment(&f.bytes).unwrap();
            assert_eq!(read_back.timings, f.timings);
            ok.then(|| i.seconds(f.timings[0].track, f.timings[0].start))
        };
        let sound_before_any_picture = at(frame(2, 160_000, 1024, KEY, b"s"));
        assert_eq!(sound_before_any_picture, None);
        assert_eq!(at(video(100, 5)), Some(0.0));
        let sound_from_a_moment_before = at(frame(2, 159_000, 1024, KEY, b"s"));
        assert_eq!(sound_from_a_moment_before, Some(0.0));
        assert_eq!(at(frame(2, 161_600, 1024, KEY, b"s")), Some(0.1));
        assert_eq!(at(video(101, 5)), Some(0.1));
        let far_ahead = [video(900, 5), frame(1, u64::MAX, 9000, KEY, b"v")];
        assert_eq!(far_ahead.map(&mut at), [None, None]);
        assert_eq!(at(video(102, 5)), Some(0.2));
    }

    #[test]
    fn a_new_timeline_goes_on_after_a_gap() {
        let Some(Part::Init(i)) = parts(&[&init(0)]).unwrap().pop() else {
            panic!("no init")
        };
        let mut r = Rebase::default();
        assert!(r.apply(&i, &mut fragment(&video(100, 5)).unwrap()));
        r.restart(2.0);
        let mut f = fragment(&video(0, 5)).unwrap();
        assert!(r.apply(&i, &mut f));
        assert!((f.video(&i).unwrap().0 - 2.0).abs() < 1e-9);
    }
}
