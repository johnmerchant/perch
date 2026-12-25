//! What the live streams on their way to the player are: codecs and size as
//! the stream says, frame and bit rate as they come. `matroska` measures
//! while it repacks, so watching costs no second look at the video.

use crate::sync::lock;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// Rates are over this many seconds of video: several key frames, which are
/// much larger than the rest.
const WINDOW: f64 = 10.0;
/// Less than this says little.
const ENOUGH: f64 = 2.0;
/// Without a frame for this long, there is no rate.
const QUIET: Duration = Duration::from_secs(3);
/// The most frames kept, whatever their times say.
const MOST: usize = 2000;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct About {
    pub codec: &'static str,
    pub width: u16,
    pub height: u16,
    /// The sound's codec and samples per second.
    pub audio: Option<(&'static str, u32)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rates {
    pub frames: f64,
    pub bits: f64,
}

/// One stream on its way to one player.
#[derive(Default)]
pub struct Meter {
    about: About,
    /// When each of the last frames is shown, and its bytes.
    frames: VecDeque<(f64, usize)>,
    last: Option<Instant>,
}

pub type Shared = Arc<Mutex<Meter>>;

impl Meter {
    pub fn describe(&mut self, about: About) {
        self.about = about;
    }

    pub fn frame(&mut self, time: f64, bytes: usize, now: Instant) {
        // The camera's clock was set, or the stream left some out.
        if self
            .frames
            .back()
            .is_some_and(|(last, _)| (time - last).abs() > ENOUGH)
        {
            self.frames.clear();
        }
        self.frames.push_back((time, bytes));
        while self.frames.len() > MOST
            || self
                .frames
                .front()
                .is_some_and(|(first, _)| time - first > WINDOW)
        {
            self.frames.pop_front();
        }
        self.last = Some(now);
    }

    fn rates(&self, now: Instant) -> Option<Rates> {
        if now.saturating_duration_since(self.last?) > QUIET {
            return None;
        }
        // Frames may come out of order.
        let times = || self.frames.iter().map(|(t, _)| *t);
        let span = times().fold(f64::MIN, f64::max) - times().fold(f64::MAX, f64::min);
        if span < ENOUGH {
            return None;
        }
        #[allow(clippy::cast_precision_loss)] // A few seconds of video.
        let (count, bytes) = (
            self.frames.len() as f64,
            self.frames.iter().map(|(_, b)| b).sum::<usize>() as f64,
        );
        let frames = (count - 1.0) / span;
        Some(Rates {
            frames,
            bits: bytes * 8.0 / count * frames,
        })
    }
}

/// The players of each stream; gone when their players are.
static PLAYING: Mutex<BTreeMap<String, Vec<Weak<Mutex<Meter>>>>> = Mutex::new(BTreeMap::new());

/// A meter for a player that opens `stream`.
pub fn open(stream: &str) -> Shared {
    let meter = Shared::default();
    let mut playing = lock(&PLAYING);
    playing.retain(|_, meters| {
        meters.retain(|m| m.strong_count() > 0);
        !meters.is_empty()
    });
    playing
        .entry(stream.to_owned())
        .or_default()
        .push(Arc::downgrade(&meter));
    meter
}

/// What `stream` is, if it plays, and its rates once they are known.
pub fn read(stream: &str) -> Option<(About, Option<Rates>)> {
    let meter = lock(&PLAYING)
        .get(stream)?
        .iter()
        .rev()
        .find_map(Weak::upgrade)?;
    let meter = lock(&meter);
    (meter.about != About::default()).then(|| (meter.about.clone(), meter.rates(Instant::now())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(meter: &mut Meter, from: f64, count: u32, now: Instant) {
        for i in 0..count {
            meter.frame(from + f64::from(i) / 20.0, 1000, now);
        }
    }

    #[test]
    fn rates_by_the_streams_own_clock() {
        let now = Instant::now();
        let mut meter = Meter::default();
        assert_eq!(meter.rates(now), None);
        feed(&mut meter, 100.0, 20, now);
        assert_eq!(meter.rates(now), None, "a second is too little");
        feed(&mut meter, 101.0, 400, now);
        let rates = meter.rates(now).unwrap();
        assert!((rates.frames - 20.0).abs() < 0.01, "{rates:?}");
        assert!((rates.bits - 160_000.0).abs() < 100.0, "{rates:?}");
        assert!(meter.frames.len() <= 202, "{}", meter.frames.len());
        assert_eq!(meter.rates(now + QUIET * 2), None, "it stopped");
    }

    #[test]
    fn frames_out_of_order_count_the_same() {
        let now = Instant::now();
        let mut meter = Meter::default();
        for i in 0..100_u32 {
            meter.frame(f64::from(i ^ 1) / 25.0, 500, now);
        }
        assert!((meter.rates(now).unwrap().frames - 25.0).abs() < 0.01);
    }

    #[test]
    fn a_jump_starts_again() {
        let now = Instant::now();
        let mut meter = Meter::default();
        feed(&mut meter, 0.0, 100, now);
        assert!(meter.rates(now).is_some());
        meter.frame(5000.0, 1000, now);
        assert_eq!(meter.rates(now), None);
    }

    #[test]
    fn a_stream_is_known_while_someone_plays_it() {
        let about = About {
            codec: "H.264",
            width: 640,
            height: 360,
            audio: None,
        };
        let first = open("info cam");
        assert_eq!(read("info cam"), None, "nothing came yet");
        lock(&first).describe(about.clone());
        let second = open("info cam");
        lock(&second).describe(about.clone());
        drop(second);
        assert_eq!(read("info cam"), Some((about, None)));
        drop(first);
        assert_eq!(read("info cam"), None);
    }
}
