use crate::sync::lock;
use nix::poll::{poll, PollFd, PollFlags, PollTimeout};
use nix::sys::eventfd::{EfdFlags, EventFd};
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::os::fd::AsFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MIN_BETWEEN_MOVES: Duration = Duration::from_millis(250);
const STOP_WHEN_SILENT_FOR: Duration = Duration::from_secs(30);
const LOOK_FOR_A_DEVICE_EVERY: Duration = Duration::from_secs(2);
const KEEP_MOVING_ABOVE_DEAD_ZONE_SHARE: f32 = 0.75;
const SWITCH_WHEN_STRONGER_BY: f32 = 1.3;

use linux_input_event_codes as code;

mod linux_input_event_codes {
    pub const X: usize = 0x00;
    pub const Y: usize = 0x01;
    pub const Z: usize = 0x02;
    pub const RX: usize = 0x03;
    pub const RY: usize = 0x04;
    pub const RZ: usize = 0x05;
    pub const GAS: usize = 0x09;
    pub const BRAKE: usize = 0x0a;
    pub const HAT_X: usize = 0x10;
    pub const HAT_Y: usize = 0x11;
    pub const MISC: usize = 0x100;
    pub const JOYSTICK_TRIGGER: usize = 0x120;
    pub const PAST_THE_JOYSTICK_PRESETS: usize = JOYSTICK_TRIGGER + 5;
    pub const SOUTH: usize = 0x130;
    pub const EAST: usize = 0x131;
    pub const NORTH: usize = 0x133;
    pub const WEST: usize = 0x134;
    pub const LEFT_SHOULDER: usize = 0x136;
    pub const RIGHT_SHOULDER: usize = 0x137;
    pub const LEFT_TRIGGER: usize = 0x138;
    pub const RIGHT_TRIGGER: usize = 0x139;
    pub const SELECT: usize = 0x13a;
    pub const START: usize = 0x13b;
    pub const PAST_THE_GAMEPAD_BUTTONS: usize = 0x140;
    pub const DPAD_UP: usize = 0x220;
    pub const DPAD_DOWN: usize = 0x221;
    pub const DPAD_LEFT: usize = 0x222;
    pub const DPAD_RIGHT: usize = 0x223;
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Axis {
    Pan,
    Tilt,
    Zoom,
    ZoomInTrigger,
    ZoomOutTrigger,
    Unused,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Button {
    Preset(usize),
    NextPreset,
    PreviousPreset,
    Stop,
    MoveWhileHeld(Move),
    Unused,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Move {
    Left,
    Right,
    Up,
    Down,
    ZoomIn,
    ZoomOut,
}

impl Move {
    fn command(self) -> &'static str {
        match self {
            Self::Left => "MOVE_LEFT",
            Self::Right => "MOVE_RIGHT",
            Self::Up => "MOVE_UP",
            Self::Down => "MOVE_DOWN",
            Self::ZoomIn => "ZOOM_IN",
            Self::ZoomOut => "ZOOM_OUT",
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Layout {
    axes: Vec<Axis>,
    buttons: Vec<Button>,
}

fn set_bits(bitmap: &str) -> Vec<usize> {
    let mut set = Vec::new();
    let lowest_word_first = bitmap.split_whitespace().rev();
    for (i, word) in lowest_word_first.enumerate() {
        let word = u64::from_str_radix(word, 16).unwrap_or(0);
        for bit in 0..64 {
            if word >> bit & 1 == 1 {
                set.push(i * 64 + bit);
            }
        }
    }
    set
}

impl Layout {
    pub fn new(abs: &str, key: &str) -> Option<Self> {
        let abs = set_bits(abs);
        let key = set_bits(key);
        let has = |c| abs.contains(&c);
        if !has(code::X)
            || !has(code::Y)
            || !key
                .iter()
                .any(|k| (code::JOYSTICK_TRIGGER..code::PAST_THE_GAMEPAD_BUTTONS).contains(k))
        {
            return None;
        }
        let triggers_on_gas_and_brake = has(code::GAS) && has(code::BRAKE);
        let triggers_beside_a_second_stick = has(code::RX) && has(code::RY);
        let second_stick_or_twist = code::RZ;
        let (zoom, zoom_in, zoom_out) = if triggers_on_gas_and_brake {
            let stick = if has(code::RY) {
                code::RY
            } else {
                second_stick_or_twist
            };
            (stick, Some(code::GAS), Some(code::BRAKE))
        } else if triggers_beside_a_second_stick {
            (code::RY, Some(code::RZ), Some(code::Z))
        } else {
            (second_stick_or_twist, None, None)
        };
        let axes = abs
            .iter()
            .map(|&a| match a {
                code::X | code::HAT_X => Axis::Pan,
                code::Y | code::HAT_Y => Axis::Tilt,
                a if Some(a) == zoom_in => Axis::ZoomInTrigger,
                a if Some(a) == zoom_out => Axis::ZoomOutTrigger,
                a if a == zoom => Axis::Zoom,
                _ => Axis::Unused,
            })
            .collect();
        let triggers_are_only_buttons = !zoom_in.is_some_and(has);
        let joystick = !key.contains(&code::SOUTH);
        let button = |k: usize| match k {
            code::SOUTH => Button::Preset(0),
            code::EAST => Button::Preset(1),
            code::WEST => Button::Preset(2),
            code::NORTH => Button::Preset(3),
            code::LEFT_SHOULDER => Button::PreviousPreset,
            code::RIGHT_SHOULDER => Button::NextPreset,
            code::LEFT_TRIGGER if triggers_are_only_buttons => Button::MoveWhileHeld(Move::ZoomOut),
            code::RIGHT_TRIGGER if triggers_are_only_buttons => Button::MoveWhileHeld(Move::ZoomIn),
            code::SELECT | code::START => Button::Stop,
            code::DPAD_UP => Button::MoveWhileHeld(Move::Up),
            code::DPAD_DOWN => Button::MoveWhileHeld(Move::Down),
            code::DPAD_LEFT => Button::MoveWhileHeld(Move::Left),
            code::DPAD_RIGHT => Button::MoveWhileHeld(Move::Right),
            code::JOYSTICK_TRIGGER if joystick => Button::Stop,
            k if joystick
                && (code::JOYSTICK_TRIGGER + 1..code::PAST_THE_JOYSTICK_PRESETS).contains(&k) =>
            {
                Button::Preset(k - code::JOYSTICK_TRIGGER - 1)
            }
            _ => Button::Unused,
        };
        let numbered_first = key.iter().filter(|&&k| k >= code::JOYSTICK_TRIGGER);
        let numbered_after = key
            .iter()
            .filter(|k| (code::MISC..code::JOYSTICK_TRIGGER).contains(k));
        Some(Self {
            axes,
            buttons: numbered_first
                .chain(numbered_after)
                .map(|&k| button(k))
                .collect(),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    pub invert_pan: bool,
    pub invert_tilt: bool,
    pub dead_zone_percent: i32,
    pub presets: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct JsEvent {
    axis: bool,
    initial: bool,
    number: usize,
    value: i16,
}

const JS_EVENT_SIZE: usize = 8;

impl JsEvent {
    fn parse(b: [u8; JS_EVENT_SIZE]) -> Option<Self> {
        let [_, _, _, _, low, high, kind, number] = b;
        let axis = match kind & 0x7f {
            1 => false,
            2 => true,
            _ => return None,
        };
        Some(Self {
            axis,
            initial: kind & 0x80 != 0,
            number: usize::from(number),
            value: i16::from_ne_bytes([low, high]),
        })
    }
}

#[derive(Clone, Copy, Default)]
struct Input {
    value: f32,
    heard: bool,
    armed: bool,
}

struct Driver {
    layout: Layout,
    options: Options,
    axes: Vec<Input>,
    buttons: Vec<Input>,
    moving: Option<Move>,
    last_move_at: Option<Instant>,
    heard_at: Instant,
    last_preset: Option<usize>,
}

impl Driver {
    fn new(layout: Layout, options: Options, now: Instant) -> Self {
        Self {
            axes: vec![Input::default(); layout.axes.len()],
            buttons: vec![Input::default(); layout.buttons.len()],
            layout,
            options,
            moving: None,
            last_move_at: None,
            heard_at: now,
            last_preset: None,
        }
    }

    fn dead_zone(&self) -> f32 {
        let percent = i16::try_from(self.options.dead_zone_percent.clamp(5, 90)).unwrap_or(30);
        f32::from(percent) / 100.0
    }

    fn event(&mut self, e: JsEvent, now: Instant) -> Vec<String> {
        self.heard_at = now;
        if e.axis {
            let Some(&axis) = self.layout.axes.get(e.number) else {
                return Vec::new();
            };
            let value = f32::from(e.value.max(-i16::MAX)) / f32::from(i16::MAX);
            let value = match axis {
                Axis::ZoomInTrigger | Axis::ZoomOutTrigger => f32::midpoint(value, 1.0),
                _ => value,
            };
            let at_rest = value.abs() < self.dead_zone();
            if let Some(input) = self.axes.get_mut(e.number) {
                input.value = value;
                input.heard = true;
                input.armed |= at_rest;
            }
            return self.steer(now);
        }
        let pressed = e.value != 0;
        let Some(&button) = self.layout.buttons.get(e.number) else {
            return Vec::new();
        };
        if let Some(input) = self.buttons.get_mut(e.number) {
            input.value = if pressed { 1.0 } else { 0.0 };
            input.heard = true;
            input.armed |= !pressed;
        }
        if let Button::MoveWhileHeld(_) = button {
            return self.steer(now);
        }
        if e.initial || !pressed {
            return Vec::new();
        }
        let count = self.options.presets.len();
        match button {
            Button::Stop => {
                self.forget_move_until_inputs_rest();
                vec!["STOP".to_owned()]
            }
            Button::Preset(n) => self.go_to(n),
            Button::NextPreset if count > 0 => {
                let n = self.last_preset.map_or(0, |p| (p + 1) % count);
                self.go_to(n)
            }
            Button::PreviousPreset if count > 0 => {
                let n = self
                    .last_preset
                    .map_or(count - 1, |p| (p + count - 1) % count);
                self.go_to(n)
            }
            _ => Vec::new(),
        }
    }

    fn go_to(&mut self, n: usize) -> Vec<String> {
        let Some(name) = self.options.presets.get(n).cloned() else {
            return Vec::new();
        };
        self.last_preset = Some(n);
        let mut commands = self.halt();
        commands.push(format!("preset_{name}"));
        commands
    }

    fn forget_move_until_inputs_rest(&mut self) {
        self.moving = None;
        let dead_zone = self.dead_zone();
        for input in self.axes.iter_mut().chain(&mut self.buttons) {
            input.armed = input.heard && input.value.abs() < dead_zone;
        }
    }

    fn halt(&mut self) -> Vec<String> {
        let moving = self.moving.is_some();
        self.forget_move_until_inputs_rest();
        if moving {
            vec!["STOP".to_owned()]
        } else {
            Vec::new()
        }
    }

    fn stop_then_use(&mut self, options: Options) -> Vec<String> {
        let commands = self.halt();
        self.options = options;
        commands
    }

    fn wanted(&self) -> Option<Move> {
        let mut strength = [
            (Move::Left, 0.0f32),
            (Move::Right, 0.0),
            (Move::Up, 0.0),
            (Move::Down, 0.0),
            (Move::ZoomIn, 0.0),
            (Move::ZoomOut, 0.0),
        ];
        let mut push = |m: Move, value: f32| {
            for s in &mut strength {
                if s.0 == m {
                    s.1 = s.1.max(value);
                }
            }
        };
        let way = |value: f32, invert: bool, if_negative: Move, if_positive: Move| {
            let value = if invert { -value } else { value };
            (
                if value < 0.0 {
                    if_negative
                } else {
                    if_positive
                },
                value.abs(),
            )
        };
        for (axis, input) in self.layout.axes.iter().zip(&self.axes) {
            if !input.armed {
                continue;
            }
            let v = input.value;
            let (m, v) = match axis {
                Axis::Pan => way(v, self.options.invert_pan, Move::Left, Move::Right),
                Axis::Tilt => way(v, self.options.invert_tilt, Move::Up, Move::Down),
                Axis::Zoom => way(v, false, Move::ZoomIn, Move::ZoomOut),
                Axis::ZoomInTrigger => (Move::ZoomIn, v),
                Axis::ZoomOutTrigger => (Move::ZoomOut, v),
                Axis::Unused => continue,
            };
            push(m, v);
        }
        for (button, input) in self.layout.buttons.iter().zip(&self.buttons) {
            if let Button::MoveWhileHeld(m) = button {
                if input.armed {
                    let (m, v) = match m {
                        Move::Left => way(-input.value, self.options.invert_pan, *m, Move::Right),
                        Move::Right => way(input.value, self.options.invert_pan, Move::Left, *m),
                        Move::Up => way(-input.value, self.options.invert_tilt, *m, Move::Down),
                        Move::Down => way(input.value, self.options.invert_tilt, Move::Up, *m),
                        _ => (*m, input.value),
                    };
                    push(m, v);
                }
            }
        }
        let (strongest, most) =
            strength
                .into_iter()
                .fold((Move::Left, 0.0), |a, b| if b.1 > a.1 { b } else { a });
        if let Some(moving) = self.moving {
            let now = strength.iter().find(|s| s.0 == moving).map_or(0.0, |s| s.1);
            if now >= self.dead_zone() * KEEP_MOVING_ABOVE_DEAD_ZONE_SHARE
                && most < now * SWITCH_WHEN_STRONGER_BY
            {
                return Some(moving);
            }
        }
        (most >= self.dead_zone()).then_some(strongest)
    }

    fn steer(&mut self, now: Instant) -> Vec<String> {
        let wanted = self.wanted();
        if wanted == self.moving {
            return Vec::new();
        }
        let mut commands = Vec::new();
        if self.moving.take().is_some() {
            commands.push("STOP".to_owned());
        }
        if let Some(m) = wanted {
            if self.next_move_in(now).is_zero() {
                commands.push(m.command().to_owned());
                self.moving = Some(m);
                self.last_move_at = Some(now);
            }
        }
        commands
    }

    fn next_move_in(&self, now: Instant) -> Duration {
        self.last_move_at.map_or(Duration::ZERO, |at| {
            MIN_BETWEEN_MOVES.saturating_sub(now.saturating_duration_since(at))
        })
    }

    fn tick(&mut self, now: Instant) -> Vec<String> {
        if self.moving.is_some()
            && now.saturating_duration_since(self.heard_at) >= STOP_WHEN_SILENT_FOR
        {
            return self.halt();
        }
        self.steer(now)
    }

    fn until_next_tick(&self, now: Instant) -> Option<Duration> {
        if self.moving.is_some() {
            Some(STOP_WHEN_SILENT_FOR.saturating_sub(now.saturating_duration_since(self.heard_at)))
        } else if self.wanted().is_some() {
            Some(self.next_move_in(now))
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Missing,
    Denied,
    Ready(String),
}

#[derive(Clone)]
struct Wanted {
    options: Options,
    ended: bool,
}

pub struct Control {
    wake: EventFd,
    wanted: Mutex<Wanted>,
}

impl Control {
    pub fn new(options: Options) -> nix::Result<Self> {
        Ok(Self {
            wake: EventFd::from_flags(EfdFlags::EFD_CLOEXEC | EfdFlags::EFD_NONBLOCK)?,
            wanted: Mutex::new(Wanted {
                options,
                ended: false,
            }),
        })
    }

    pub fn set_options(&self, options: Options) {
        lock(&self.wanted).options = options;
        let _ = self.wake.write(1);
    }

    pub fn end(&self) {
        lock(&self.wanted).ended = true;
        let _ = self.wake.write(1);
    }
}

pub fn root() -> PathBuf {
    std::env::var_os("PERCH_INPUT_ROOT").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

const TRIED_AS_A_SANDBOX_MAY_FORBID_LISTING: std::ops::Range<u32> = 0..32;

fn open(root: &Path) -> Result<(File, Layout, String), Status> {
    let mut status = Status::Missing;
    for n in TRIED_AS_A_SANDBOX_MAY_FORBID_LISTING {
        let sys = root.join(format!("sys/class/input/js{n}/device"));
        let read = |name: &str| std::fs::read_to_string(sys.join(name)).unwrap_or_default();
        let Some(layout) = Layout::new(&read("capabilities/abs"), &read("capabilities/key")) else {
            continue;
        };
        let device = File::options()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(root.join(format!("dev/input/js{n}")));
        match device {
            Ok(device) => return Ok((device, layout, read("name").trim().to_owned())),
            Err(e) if e.kind() == ErrorKind::PermissionDenied => status = Status::Denied,
            Err(_) => {}
        }
    }
    Err(status)
}

const PAUSE_RATHER_THAN_SPIN: Duration = Duration::from_millis(100);

fn wait(control: &Control, device: Option<&File>, most: Option<Duration>) {
    let most = most.map_or(PollTimeout::NONE, |d| {
        let surely_due = d + Duration::from_millis(1);
        PollTimeout::try_from(surely_due).unwrap_or(PollTimeout::MAX)
    });
    let mut fds = vec![PollFd::new(control.wake.as_fd(), PollFlags::POLLIN)];
    if let Some(device) = device {
        fds.push(PollFd::new(device.as_fd(), PollFlags::POLLIN));
    }
    if poll(&mut fds, most).is_err_and(|e| e != nix::errno::Errno::EINTR) {
        std::thread::sleep(PAUSE_RATHER_THAN_SPIN);
    }
    let _ = control.wake.read();
}

fn read(device: &mut File) -> std::io::Result<Vec<JsEvent>> {
    let mut buffer = [0; JS_EVENT_SIZE * 64];
    match device.read(&mut buffer) {
        Ok(0) => Err(ErrorKind::UnexpectedEof.into()),
        Ok(n) => Ok(buffer[..n]
            .as_chunks()
            .0
            .iter()
            .filter_map(|b| JsEvent::parse(*b))
            .collect()),
        Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
            Ok(Vec::new())
        }
        Err(e) => Err(e),
    }
}

pub fn run(root: &Path, control: &Control, send: impl Fn(&str), say: impl Fn(Status)) {
    let mut said = None;
    let mut say = |status: Status| {
        if said.as_ref() != Some(&status) {
            say(status.clone());
            said = Some(status);
        }
    };
    let send_all = |commands: Vec<String>| {
        for c in &commands {
            send(c);
        }
    };
    let mut open_device: Option<(File, Driver)> = None;
    loop {
        let Wanted { options, ended } = lock(&control.wanted).clone();
        if ended {
            if let Some((_, driver)) = &mut open_device {
                send_all(driver.halt());
            }
            return;
        }
        let Some((device, driver)) = &mut open_device else {
            match open(root) {
                Ok((device, layout, name)) => {
                    log::info!("gamepad: using {name}");
                    say(Status::Ready(name));
                    open_device = Some((device, Driver::new(layout, options, Instant::now())));
                }
                Err(status) => {
                    say(status);
                    wait(control, None, Some(LOOK_FOR_A_DEVICE_EVERY));
                }
            }
            continue;
        };
        if driver.options != options {
            send_all(driver.stop_then_use(options));
        }
        wait(
            control,
            Some(device),
            driver.until_next_tick(Instant::now()),
        );
        let commands = match read(device) {
            Ok(events) => {
                let now = Instant::now();
                let mut commands: Vec<String> = events
                    .into_iter()
                    .flat_map(|e| driver.event(e, now))
                    .collect();
                commands.extend(driver.tick(now));
                commands
            }
            Err(e) => {
                log::info!("gamepad: gone ({e})");
                let commands = driver.halt();
                open_device = None;
                say(Status::Missing);
                commands
            }
        };
        send_all(commands);
        if open_device.is_none() {
            wait(control, None, Some(LOOK_FOR_A_DEVICE_EVERY));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::{mpsc, Arc};

    const PAD_ABS: &str = "3003f";
    const PAD_KEY: &str = "7cdb000000000000 0 0 0 0";
    const PAD_WITH_GAS_AND_BRAKE_ABS: &str = "30627";
    const JOYSTICK_ABS: &str = "30063";
    const JOYSTICK_KEY: &str = "fff00000000 0 0 0 0";

    fn driver_at_rest(abs: &str, key: &str) -> (Driver, Instant) {
        let now = Instant::now();
        let options = Options {
            dead_zone_percent: 30,
            presets: ["gate", "street", "drive"].map(str::to_owned).to_vec(),
            ..Options::default()
        };
        let mut d = Driver::new(Layout::new(abs, key).unwrap(), options, now);
        for number in 0..d.axes.len() {
            let trigger = matches!(
                d.layout.axes[number],
                Axis::ZoomInTrigger | Axis::ZoomOutTrigger
            );
            let value = if trigger { -32767 } else { 0 };
            assert_eq!(d.event(axis(number, value), now), NO_COMMANDS);
        }
        for number in 0..d.buttons.len() {
            assert_eq!(d.event(button(number, false), now), NO_COMMANDS);
        }
        (d, now)
    }

    fn axis(number: usize, value: i16) -> JsEvent {
        JsEvent {
            axis: true,
            initial: false,
            number,
            value,
        }
    }

    fn button(number: usize, pressed: bool) -> JsEvent {
        JsEvent {
            axis: false,
            initial: false,
            number,
            value: i16::from(pressed),
        }
    }

    const LATER: Duration = Duration::from_secs(1);
    const NO_COMMANDS: [&str; 0] = [];

    #[test]
    fn capability_words_come_highest_first() {
        assert_eq!(set_bits("3 0"), [64, 65]);
        assert_eq!(set_bits("8000000000000001"), [0, 63]);
        assert_eq!(set_bits("nonsense"), Vec::<usize>::new());
    }

    #[test]
    fn a_gamepad_has_triggers_on_z_and_rz_beside_a_second_stick() {
        let pad = Layout::new(PAD_ABS, PAD_KEY).unwrap();
        assert_eq!(
            pad.axes,
            [
                Axis::Pan,
                Axis::Tilt,
                Axis::ZoomOutTrigger,
                Axis::Unused,
                Axis::Zoom,
                Axis::ZoomInTrigger,
                Axis::Pan,
                Axis::Tilt
            ]
        );
        assert_eq!(pad.buttons.len(), 11);
        assert_eq!(pad.buttons[0], Button::Preset(0));
        assert_eq!(pad.buttons[6], Button::Stop);
    }

    #[test]
    fn triggers_on_gas_and_brake_leave_z_and_rz_to_the_second_stick() {
        let gas = Layout::new(PAD_WITH_GAS_AND_BRAKE_ABS, PAD_KEY).unwrap();
        assert_eq!(
            gas.axes,
            [
                Axis::Pan,
                Axis::Tilt,
                Axis::Unused,
                Axis::Zoom,
                Axis::ZoomInTrigger,
                Axis::ZoomOutTrigger,
                Axis::Pan,
                Axis::Tilt
            ]
        );
    }

    #[test]
    fn a_joystick_zooms_by_twist_stops_by_trigger_and_has_four_presets() {
        let stick = Layout::new(JOYSTICK_ABS, JOYSTICK_KEY).unwrap();
        assert_eq!(stick.axes[2], Axis::Zoom);
        assert_eq!(stick.axes[3], Axis::Unused);
        assert_eq!(stick.buttons[0], Button::Stop);
        assert_eq!(stick.buttons[1], Button::Preset(0));
        assert_eq!(stick.buttons[4], Button::Preset(3));
        assert_eq!(stick.buttons[5], Button::Unused);
    }

    #[test]
    fn the_kernel_numbers_buttons_below_the_joystick_ones_last() {
        let misc_and_south = "1000000000001 0 0 0 0";
        let pad = Layout::new("3", misc_and_south).unwrap();
        assert_eq!(pad.buttons, [Button::Preset(0), Button::Unused]);
    }

    #[test]
    fn a_mouse_a_keyboard_and_nothing_are_no_gamepad() {
        assert_eq!(Layout::new("3", "1f0000 0 0 0 0"), None);
        assert_eq!(Layout::new("0", "fffffffffffffffe"), None);
        assert_eq!(Layout::new("", ""), None);
    }

    #[test]
    fn parses_events() {
        let [low, high] = (-32767i16).to_ne_bytes();
        let e = JsEvent::parse([1, 2, 3, 4, low, high, 0x82, 5]).unwrap();
        assert!(e.axis && e.initial);
        assert_eq!((e.number, e.value), (5, -32767));
        assert_eq!(JsEvent::parse([0; 8]), None);
    }

    #[test]
    fn moves_while_the_stick_is_held_and_stops_at_rest() {
        let (mut d, t) = driver_at_rest(PAD_ABS, PAD_KEY);
        assert_eq!(d.event(axis(0, 8000), t), NO_COMMANDS, "in the dead zone");
        assert_eq!(d.event(axis(0, -20000), t), ["MOVE_LEFT"]);
        assert_eq!(d.event(axis(0, -32767), t), NO_COMMANDS, "once is enough");
        assert_eq!(d.event(axis(0, -9000), t), NO_COMMANDS, "no flicker");
        assert_eq!(d.event(axis(0, -1000), t), ["STOP"]);
        assert_eq!(d.halt(), NO_COMMANDS, "already stopped");
    }

    #[test]
    fn the_much_stronger_direction_takes_over_and_gives_back() {
        let (mut d, t) = driver_at_rest(PAD_ABS, PAD_KEY);
        assert_eq!(d.event(axis(1, -20000), t), ["MOVE_UP"]);
        assert_eq!(d.event(axis(0, 21000), t), NO_COMMANDS, "not much stronger");
        assert_eq!(d.event(axis(0, 32767), t), ["STOP"]);
        assert!(!d.until_next_tick(t).unwrap().is_zero());
        assert_eq!(d.tick(t + LATER), ["MOVE_RIGHT"]);
        assert_eq!(d.event(axis(0, 0), t + LATER), ["STOP"]);
        assert_eq!(d.tick(t + LATER * 2), ["MOVE_UP"]);
    }

    #[test]
    fn moves_wait_for_each_other_but_a_stop_never_waits() {
        let (mut d, t) = driver_at_rest(PAD_ABS, PAD_KEY);
        assert_eq!(d.event(axis(0, 32767), t), ["MOVE_RIGHT"]);
        assert_eq!(d.event(axis(0, 0), t), ["STOP"]);
        assert_eq!(d.event(axis(0, 32767), t), NO_COMMANDS);
        assert_eq!(d.until_next_tick(t), Some(MIN_BETWEEN_MOVES));
        assert_eq!(d.tick(t + MIN_BETWEEN_MOVES), ["MOVE_RIGHT"]);
    }

    #[test]
    fn new_options_stop_a_move_before_an_axis_means_the_other_way() {
        let (mut d, t) = driver_at_rest(PAD_ABS, PAD_KEY);
        assert_eq!(d.event(axis(0, 32767), t), ["MOVE_RIGHT"]);
        let inverted = Options {
            invert_pan: true,
            ..d.options.clone()
        };
        assert_eq!(d.stop_then_use(inverted), ["STOP"]);
        assert_eq!(d.tick(t + LATER), NO_COMMANDS);
    }

    #[test]
    fn zooms_with_triggers_or_the_second_stick() {
        let (mut d, t) = driver_at_rest(PAD_ABS, PAD_KEY);
        assert_eq!(d.event(axis(5, 20000), t), ["ZOOM_IN"]);
        assert_eq!(d.event(axis(5, -32767), t), ["STOP"]);
        assert_eq!(d.event(axis(2, 20000), t + LATER), ["ZOOM_OUT"]);
        assert_eq!(d.event(axis(2, -32767), t + LATER), ["STOP"]);
        assert_eq!(d.event(axis(4, -32767), t + LATER * 2), ["ZOOM_IN"]);
        assert_eq!(d.event(axis(4, 0), t + LATER * 2), ["STOP"]);
    }

    #[test]
    fn inverts_axes() {
        let (mut d, t) = driver_at_rest(PAD_ABS, PAD_KEY);
        d.options.invert_pan = true;
        d.options.invert_tilt = true;
        assert_eq!(d.event(axis(6, -32767), t), ["MOVE_RIGHT"]);
        assert_eq!(d.event(axis(6, 0), t), ["STOP"]);
        assert_eq!(d.event(axis(1, -32767), t + LATER), ["MOVE_DOWN"]);
    }

    #[test]
    fn preset_buttons_go_to_presets_and_shoulders_step_from_the_last() {
        let (mut d, t) = driver_at_rest(PAD_ABS, PAD_KEY);
        assert_eq!(d.event(button(1, true), t), ["preset_street"]);
        assert_eq!(d.event(button(1, false), t), NO_COMMANDS);
        assert_eq!(d.event(button(3, true), t).len(), 1);
        assert_eq!(d.event(button(2, true), t), NO_COMMANDS, "no fourth preset");
        assert_eq!(d.event(button(5, true), t), ["preset_gate"]);
        assert_eq!(d.event(button(4, true), t), ["preset_drive"]);
    }

    #[test]
    fn the_stop_button_stops_a_camera_something_else_moved() {
        let (mut d, t) = driver_at_rest(PAD_ABS, PAD_KEY);
        assert_eq!(d.moving, None);
        assert_eq!(d.event(button(7, true), t), ["STOP"]);
    }

    #[test]
    fn a_preset_or_stop_takes_over_from_a_held_stick_until_it_is_let_go() {
        let (mut d, t) = driver_at_rest(PAD_ABS, PAD_KEY);
        assert_eq!(d.event(axis(0, 32767), t), ["MOVE_RIGHT"]);
        assert_eq!(d.event(button(0, true), t), ["STOP", "preset_gate"]);
        assert_eq!(d.event(axis(0, 32000), t + LATER), NO_COMMANDS);
        assert_eq!(d.event(button(7, true), t + LATER), ["STOP"]);
        assert_eq!(d.event(axis(0, 0), t + LATER), NO_COMMANDS);
        assert_eq!(d.event(axis(0, 32000), t + LATER), ["MOVE_RIGHT"]);
    }

    #[test]
    fn a_stick_held_when_opened_moves_nothing_until_let_go() {
        let now = Instant::now();
        let layout = Layout::new(PAD_ABS, PAD_KEY).unwrap();
        let mut d = Driver::new(layout, Options::default(), now);
        let held = JsEvent {
            initial: true,
            ..axis(0, 32767)
        };
        assert_eq!(d.event(held, now), NO_COMMANDS);
        assert_eq!(d.event(axis(0, 30000), now), NO_COMMANDS);
        assert_eq!(d.event(axis(0, 0), now), NO_COMMANDS);
        assert_eq!(d.event(axis(0, 30000), now), ["MOVE_RIGHT"]);
    }

    #[test]
    fn a_button_held_when_opened_is_not_a_press() {
        let (mut d, now) = driver_at_rest(PAD_ABS, PAD_KEY);
        let held = JsEvent {
            initial: true,
            ..button(7, true)
        };
        assert_eq!(d.event(held, now), NO_COMMANDS);
    }

    #[test]
    fn a_change_of_settings_does_not_free_a_stick_not_heard_from() {
        let now = Instant::now();
        let mut d = Driver::new(
            Layout::new(PAD_ABS, PAD_KEY).unwrap(),
            Options::default(),
            now,
        );
        assert_eq!(d.halt(), NO_COMMANDS);
        assert_eq!(d.event(axis(0, 32000), now), NO_COMMANDS);
        assert_eq!(d.event(axis(0, 0), now), NO_COMMANDS);
        assert_eq!(d.event(axis(0, 32000), now), ["MOVE_RIGHT"]);
    }

    #[test]
    fn a_silent_device_stops_the_camera() {
        let (mut d, t) = driver_at_rest(PAD_ABS, PAD_KEY);
        assert_eq!(d.event(axis(0, 32767), t), ["MOVE_RIGHT"]);
        assert_eq!(d.until_next_tick(t), Some(STOP_WHEN_SILENT_FOR));
        assert_eq!(d.tick(t + STOP_WHEN_SILENT_FOR / 2), NO_COMMANDS);
        assert_eq!(d.tick(t + STOP_WHEN_SILENT_FOR), ["STOP"]);
        assert_eq!(d.tick(t + STOP_WHEN_SILENT_FOR * 2), NO_COMMANDS);
        assert_eq!(d.until_next_tick(t + STOP_WHEN_SILENT_FOR * 2), None);
    }

    #[test]
    fn random_events_only_move_a_stopped_camera_and_halt_always_stops_it() {
        let mut seed = 7u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            seed >> 16
        };
        for (abs, key) in [
            (PAD_ABS, PAD_KEY),
            (PAD_WITH_GAS_AND_BRAKE_ABS, PAD_KEY),
            (JOYSTICK_ABS, JOYSTICK_KEY),
        ] {
            let (mut d, mut now) = driver_at_rest(abs, key);
            let mut moving = false;
            let mut check = |commands: Vec<String>| {
                for c in commands {
                    match c.as_str() {
                        "STOP" => moving = false,
                        c if c.starts_with("preset_") => assert!(!moving),
                        _ => {
                            assert!(!moving, "{c} while moving");
                            moving = true;
                        }
                    }
                }
                moving
            };
            for _ in 0..20_000 {
                now += Duration::from_millis(u64::from(next() % 200));
                let [low, high, ..] = next().to_le_bytes();
                let [kind, number, ..] = next().to_le_bytes();
                let kind = [1, 2, 2, 2, 0x81, 0x82][usize::from(kind) % 6];
                let raw = [0, 0, 0, 0, low, high, kind, number % 16];
                let commands = d.event(JsEvent::parse(raw).unwrap(), now);
                check(commands);
                if next().is_multiple_of(50) {
                    let commands = d.halt();
                    assert!(!check(commands));
                }
            }
        }
    }

    fn device_tree_with_a_pipe_as_gamepad(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("perch-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let sys = root.join("sys/class/input/js0/device");
        std::fs::create_dir_all(sys.join("capabilities")).unwrap();
        std::fs::create_dir_all(root.join("dev/input")).unwrap();
        std::fs::write(sys.join("name"), "Test Pad\n").unwrap();
        std::fs::write(sys.join("capabilities/abs"), PAD_ABS).unwrap();
        std::fs::write(sys.join("capabilities/key"), PAD_KEY).unwrap();
        let made = std::process::Command::new("mkfifo")
            .arg(root.join("dev/input/js0"))
            .status()
            .unwrap();
        assert!(made.success());
        root
    }

    fn write(pipe: &mut File, number: u8, value: i16) {
        let [low, high] = value.to_ne_bytes();
        pipe.write_all(&[0, 0, 0, 0, low, high, 2, number]).unwrap();
    }

    #[test]
    fn the_thread_stops_the_camera_when_unplugged_and_when_ended() {
        let root = device_tree_with_a_pipe_as_gamepad("gamepad");
        let device = root.join("dev/input/js0");
        let plug_without_waiting_for_a_reader =
            || File::options().read(true).write(true).open(&device);
        let mut pipe = plug_without_waiting_for_a_reader().unwrap();
        let control = Arc::new(Control::new(Options::default()).unwrap());
        let (sent, commands) = mpsc::channel();
        let (say, statuses) = mpsc::channel();
        let thread = std::thread::spawn({
            let (control, root) = (Arc::clone(&control), root.clone());
            move || {
                run(
                    &root,
                    &control,
                    |c| sent.send(c.to_owned()).unwrap(),
                    |s| say.send(s).unwrap(),
                );
            }
        });
        let wait = Duration::from_secs(10);
        let ready = Status::Ready("Test Pad".to_owned());
        assert_eq!(statuses.recv_timeout(wait).unwrap(), ready);
        write(&mut pipe, 0, 0);
        write(&mut pipe, 0, -32767);
        assert_eq!(commands.recv_timeout(wait).unwrap(), "MOVE_LEFT");
        drop(pipe);
        assert_eq!(commands.recv_timeout(wait).unwrap(), "STOP");
        assert_eq!(statuses.recv_timeout(wait).unwrap(), Status::Missing);
        let mut pipe = plug_without_waiting_for_a_reader().unwrap();
        assert_eq!(statuses.recv_timeout(wait).unwrap(), ready);
        write(&mut pipe, 1, 0);
        write(&mut pipe, 1, 32767);
        assert_eq!(commands.recv_timeout(wait).unwrap(), "MOVE_DOWN");
        control.end();
        assert_eq!(commands.recv_timeout(wait).unwrap(), "STOP");
        thread.join().unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_device_opens_where_a_sandbox_forbids_listing_them() {
        use std::os::unix::fs::PermissionsExt;
        let root = device_tree_with_a_pipe_as_gamepad("gamepad-unlisted");
        let devices = root.join("dev/input");
        let set_mode = |mode| {
            std::fs::set_permissions(&devices, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        set_mode(0o300);
        let opened = open(&root).map(|(_, _, name)| name);
        set_mode(0o700);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(opened.unwrap(), "Test Pad");
    }
}
