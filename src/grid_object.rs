//! `GridPlayback`: History's grid of cameras playing the same stretch of
//! time. Each tile reports how it is doing; this works out the grid's clock,
//! whether it plays, and when every camera is done with the stretch, so QML
//! need not loop over its tiles.

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module, so the crate's
// `unsafe_code = "deny"` is lifted for this file only. The generated code
// also boxes the Rust struct and compares the f64 property for changes.
// A tile reports plain flags, as QML has them.
#![allow(
    clippy::fn_params_excessive_bools,
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    clippy::float_cmp
)]

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// The latest wall-clock time (Unix seconds) any tile has played
        /// to, or the stretch's start before any has.
        #[qproperty(f64, clock)]
        /// Some tile is playing.
        #[qproperty(bool, playing)]
        /// The grid is done with the stretch: some tile played to its end,
        /// and every other also ended, failed, or has no video for it.
        #[qproperty(bool, done)]
        type GridPlayback = super::GridPlaybackRust;

        /// A tile's state: its wall clock, whether it shows video past the
        /// stretch's start, whether it plays, whether it played to the end,
        /// and whether it is idle (failed, or has no video).
        #[qinvokable]
        fn report(
            self: Pin<&mut Self>,
            camera: &QString,
            wall_clock: f64,
            showing: bool,
            playing: bool,
            ended: bool,
            idle: bool,
        );

        /// A new stretch from `start` over `tiles` cameras: forget the last.
        #[qinvokable]
        fn reset(self: Pin<&mut Self>, start: f64, tiles: i32);
    }
}

use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tile {
    pub wall_clock: f64,
    pub showing: bool,
    pub playing: bool,
    pub ended: bool,
    pub idle: bool,
}

#[derive(Default)]
pub struct GridPlaybackRust {
    clock: f64,
    playing: bool,
    done: bool,
    start: f64,
    expected: usize,
    tiles: BTreeMap<String, Tile>,
}

/// The grid's (clock, playing, done) from its tiles' reports.
pub fn summary(start: f64, expected: usize, tiles: &BTreeMap<String, Tile>) -> (f64, bool, bool) {
    let clock = tiles
        .values()
        .filter(|t| t.showing)
        .map(|t| t.wall_clock)
        .fold(None, |max: Option<f64>, c| {
            Some(max.map_or(c, |m| m.max(c)))
        })
        .unwrap_or(start);
    let playing = tiles.values().any(|t| t.playing);
    let done = expected > 0
        && tiles.len() >= expected
        && tiles.values().any(|t| t.ended)
        && tiles.values().all(|t| t.ended || t.idle);
    (clock, playing, done)
}

impl qobject::GridPlayback {
    pub fn report(
        mut self: Pin<&mut Self>,
        camera: &QString,
        wall_clock: f64,
        showing: bool,
        playing: bool,
        ended: bool,
        idle: bool,
    ) {
        let tile = Tile {
            wall_clock,
            showing,
            playing,
            ended,
            idle,
        };
        self.as_mut()
            .rust_mut()
            .tiles
            .insert(camera.to_string(), tile);
        self.update();
    }

    pub fn reset(mut self: Pin<&mut Self>, start: f64, tiles: i32) {
        let mut r = self.as_mut().rust_mut();
        r.start = start;
        r.expected = usize::try_from(tiles).unwrap_or(0);
        r.tiles.clear();
        self.update();
    }

    fn update(mut self: Pin<&mut Self>) {
        let (clock, playing, done) = summary(self.start, self.expected, &self.tiles);
        // The setters leave unchanged values alone.
        self.as_mut().set_clock(clock);
        self.as_mut().set_playing(playing);
        self.as_mut().set_done(done);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(wall_clock: f64, showing: bool, playing: bool, ended: bool, idle: bool) -> Tile {
        Tile {
            wall_clock,
            showing,
            playing,
            ended,
            idle,
        }
    }

    #[test]
    fn grid_follows_its_tiles() {
        let mut tiles = BTreeMap::new();
        assert_eq!(summary(100.0, 2, &tiles), (100.0, false, false));
        tiles.insert("a".into(), tile(130.0, true, true, false, false));
        tiles.insert("b".into(), tile(900.0, false, false, false, true));
        // A tile showing no video doesn't move the clock.
        assert_eq!(summary(100.0, 2, &tiles), (130.0, true, false));
        tiles.insert("a".into(), tile(160.0, true, false, true, false));
        assert_eq!(summary(100.0, 2, &tiles), (160.0, false, true));
        // Done only once every camera has reported.
        assert!(!summary(100.0, 3, &tiles).2);
        assert!(!summary(100.0, 0, &BTreeMap::new()).2);
    }

    #[test]
    fn loading_tiles_are_not_done() {
        // At a stretch's start no tile has video yet: that is not the end.
        let tiles: BTreeMap<String, Tile> = [
            ("a", tile(0.0, false, false, false, true)),
            ("b", tile(0.0, false, false, false, true)),
        ]
        .into_iter()
        .map(|(k, t)| (k.to_owned(), t))
        .collect();
        assert!(!summary(100.0, 2, &tiles).2);
    }
}
