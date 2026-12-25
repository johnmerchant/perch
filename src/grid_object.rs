#![allow(
    clippy::fn_params_excessive_bools,
    reason = "a tile reports plain flags, as QML has them"
)]
#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    clippy::float_cmp,
    reason = "cxx-qt needs unsafe extern C++, generates unsafe glue and takes no attribute on its bridge"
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
        #[qproperty(f64, clock)]
        #[qproperty(bool, playing)]
        #[qproperty(bool, done)]
        type GridPlayback = super::GridPlaybackRust;

        #[qinvokable]
        fn report(
            self: Pin<&mut Self>,
            camera: &QString,
            wall_clock_unix_seconds: f64,
            showing: bool,
            playing: bool,
            ended: bool,
            idle: bool,
        );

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
    pub wall_clock_unix_seconds: f64,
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
    expected_tiles: usize,
    tiles: BTreeMap<String, Tile>,
}

pub fn clock_playing_done(
    start: f64,
    expected: usize,
    tiles: &BTreeMap<String, Tile>,
) -> (f64, bool, bool) {
    let clock = tiles
        .values()
        .filter(|t| t.showing)
        .map(|t| t.wall_clock_unix_seconds)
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
        wall_clock_unix_seconds: f64,
        showing: bool,
        playing: bool,
        ended: bool,
        idle: bool,
    ) {
        let tile = Tile {
            wall_clock_unix_seconds,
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
        r.expected_tiles = usize::try_from(tiles).unwrap_or(0);
        r.tiles.clear();
        self.update();
    }

    fn update(mut self: Pin<&mut Self>) {
        let (clock, playing, done) =
            clock_playing_done(self.start, self.expected_tiles, &self.tiles);
        self.as_mut().set_clock(clock);
        self.as_mut().set_playing(playing);
        self.as_mut().set_done(done);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(
        wall_clock_unix_seconds: f64,
        showing: bool,
        playing: bool,
        ended: bool,
        idle: bool,
    ) -> Tile {
        Tile {
            wall_clock_unix_seconds,
            showing,
            playing,
            ended,
            idle,
        }
    }

    #[test]
    fn the_clock_follows_the_furthest_tile_that_shows_video() {
        let mut tiles = BTreeMap::new();
        assert_eq!(clock_playing_done(100.0, 2, &tiles), (100.0, false, false));
        tiles.insert("a".into(), tile(130.0, true, true, false, false));
        tiles.insert("b".into(), tile(900.0, false, false, false, true));
        assert_eq!(clock_playing_done(100.0, 2, &tiles), (130.0, true, false));
        tiles.insert("a".into(), tile(160.0, true, false, true, false));
        assert_eq!(clock_playing_done(100.0, 2, &tiles), (160.0, false, true));
    }

    #[test]
    fn done_only_once_every_camera_has_reported() {
        let tiles = BTreeMap::from([
            ("a".to_owned(), tile(160.0, true, false, true, false)),
            ("b".to_owned(), tile(900.0, false, false, false, true)),
        ]);
        assert!(clock_playing_done(100.0, 2, &tiles).2);
        assert!(!clock_playing_done(100.0, 3, &tiles).2);
        assert!(!clock_playing_done(100.0, 0, &BTreeMap::new()).2);
    }

    #[test]
    fn idle_tiles_are_not_done_until_one_has_played_to_the_end() {
        let tiles: BTreeMap<String, Tile> = [
            ("a", tile(0.0, false, false, false, true)),
            ("b", tile(0.0, false, false, false, true)),
        ]
        .into_iter()
        .map(|(k, t)| (k.to_owned(), t))
        .collect();
        assert!(!clock_playing_done(100.0, 2, &tiles).2);
    }
}
