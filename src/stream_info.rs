use crate::sync::lock;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

const WINDOW_OF_SEVERAL_KEY_FRAMES_SECONDS: f64 = 10.0;
const LEAST_MEASURED_SECONDS: f64 = 2.0;
const STOPPED_AFTER: Duration = Duration::from_secs(3);
const MOST_FRAMES_KEPT: usize = 2000;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct About {
    pub codec: &'static str,
    pub width: u16,
    pub height: u16,
    pub audio: Option<(&'static str, u32)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rates {
    pub frames: f64,
    pub bits: f64,
}

struct Frame {
    shown_at: f64,
    bytes: usize,
}

#[derive(Default)]
pub struct Meter {
    about: About,
    frames: VecDeque<Frame>,
    last: Option<Instant>,
}

pub type Shared = Arc<Mutex<Meter>>;

impl Meter {
    pub fn describe(&mut self, about: About) {
        self.about = about;
    }

    pub fn frame(&mut self, shown_at: f64, bytes: usize, now: Instant) {
        let clock_set_or_frames_left_out = self
            .frames
            .back()
            .is_some_and(|last| (shown_at - last.shown_at).abs() > LEAST_MEASURED_SECONDS);
        if clock_set_or_frames_left_out {
            self.frames.clear();
        }
        self.frames.push_back(Frame { shown_at, bytes });
        while self.frames.len() > MOST_FRAMES_KEPT
            || self.frames.front().is_some_and(|first| {
                shown_at - first.shown_at > WINDOW_OF_SEVERAL_KEY_FRAMES_SECONDS
            })
        {
            self.frames.pop_front();
        }
        self.last = Some(now);
    }

    fn rates(&self, now: Instant) -> Option<Rates> {
        if now.saturating_duration_since(self.last?) > STOPPED_AFTER {
            return None;
        }
        let times = || self.frames.iter().map(|f| f.shown_at);
        let span = times().fold(f64::MIN, f64::max) - times().fold(f64::MAX, f64::min);
        if span < LEAST_MEASURED_SECONDS {
            return None;
        }
        #[allow(clippy::cast_precision_loss, reason = "a few seconds of video")]
        let (count, bytes) = (
            self.frames.len() as f64,
            self.frames.iter().map(|f| f.bytes).sum::<usize>() as f64,
        );
        let frames = (count - 1.0) / span;
        Some(Rates {
            frames,
            bits: bytes * 8.0 / count * frames,
        })
    }
}

static PLAYERS_BY_STREAM: Mutex<BTreeMap<String, Vec<Weak<Mutex<Meter>>>>> =
    Mutex::new(BTreeMap::new());

pub fn open(stream: &str) -> Shared {
    let meter = Shared::default();
    let mut playing = lock(&PLAYERS_BY_STREAM);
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

pub fn read(stream: &str) -> Option<(About, Option<Rates>)> {
    let meter = lock(&PLAYERS_BY_STREAM)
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
        assert_eq!(meter.rates(now + STOPPED_AFTER * 2), None, "it stopped");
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
    fn frames_kept_are_bounded_whatever_their_times_say() {
        let now = Instant::now();
        let mut meter = Meter::default();
        for _ in 0..MOST_FRAMES_KEPT + 10 {
            meter.frame(1.0, 500, now);
        }
        assert_eq!(meter.frames.len(), MOST_FRAMES_KEPT);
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
