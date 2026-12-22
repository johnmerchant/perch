//! Moving a PTZ camera with a gamepad or joystick: which stick, trigger and
//! button does what, and the thread that reads the device while a camera's
//! page wants it.
//!
//! It reads the kernel's joystick devices (`/dev/input/js*`), whose events
//! are eight plain bytes with every axis already scaled, so it needs no
//! library and no ioctl. What each axis and button is comes from the
//! device's capabilities in sysfs. The device is only read, never grabbed.
//!
//! Frigate moves a camera at one fixed speed, in one direction at a time,
//! until told to stop. So a stick gives its stronger direction, and every
//! way of letting go (the stick at rest, the device unplugged, the page or
//! window left) sends `STOP`.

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

/// Wait this long between one move and the next, so a stick rolled around
/// does not queue up commands Frigate carries out one by one. Stopping
/// never waits.
const BETWEEN_MOVES: Duration = Duration::from_millis(250);
/// Stop a move after this long without anything from the device: its
/// battery may be flat, or something is lying on it.
const SILENT: Duration = Duration::from_secs(30);
/// Look for a gamepad this often while there is none.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// A direction keeps going down to this much of the dead zone, and until
/// another is this much stronger, so it does not flicker at the edge.
const KEEP: f32 = 0.75;
const STRONGER: f32 = 1.3;

/// The kernel's codes (linux/input-event-codes.h).
mod code {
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
    /// The first joystick button (its trigger), and the four after it.
    pub const JOYSTICK: usize = 0x120;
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
    /// Past the last gamepad button.
    pub const DIGI: usize = 0x140;
    pub const DPAD_UP: usize = 0x220;
    pub const DPAD_DOWN: usize = 0x221;
    pub const DPAD_LEFT: usize = 0x222;
    pub const DPAD_RIGHT: usize = 0x223;
}

/// What an axis moves; `Trigger`s rest at one end, the rest in the middle.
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
    /// The preset at this place in the camera's list.
    Preset(usize),
    NextPreset,
    PreviousPreset,
    Stop,
    /// Moves while held.
    Hold(Move),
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

/// What a device's axes and buttons do, in the order its events number them.
#[derive(Debug, PartialEq)]
pub struct Layout {
    axes: Vec<Axis>,
    buttons: Vec<Button>,
}

/// The bits set in a sysfs capability bitmap: hexadecimal words, the
/// highest first.
fn bits(bitmap: &str) -> Vec<usize> {
    let mut set = Vec::new();
    for (i, word) in bitmap.split_whitespace().rev().enumerate() {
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
    /// From a device's `capabilities/abs` and `capabilities/key`; none if
    /// it is no gamepad or joystick (a stick, and a button of one).
    pub fn new(abs: &str, key: &str) -> Option<Self> {
        let abs = bits(abs);
        let key = bits(key);
        let has = |c| abs.contains(&c);
        if !has(code::X)
            || !has(code::Y)
            || !key.iter().any(|k| (code::JOYSTICK..code::DIGI).contains(k))
        {
            return None;
        }
        // Where the triggers and the second stick are differs: Z and RZ are
        // the triggers beside a second stick on RX and RY, unless the
        // triggers are GAS and BRAKE; without RX and RY they are the
        // second stick (or a joystick's twist).
        let (zoom, zoom_in, zoom_out) = if has(code::GAS) && has(code::BRAKE) {
            let stick = if has(code::RY) { code::RY } else { code::RZ };
            (stick, Some(code::GAS), Some(code::BRAKE))
        } else if has(code::RX) && has(code::RY) {
            (code::RY, Some(code::RZ), Some(code::Z))
        } else {
            (code::RZ, None, None)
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
        // Triggers that are axes too also press a button: once is enough.
        let digital = !zoom_in.is_some_and(has);
        let gamepad = key.contains(&code::SOUTH);
        let button = |k: usize| match k {
            code::SOUTH => Button::Preset(0),
            code::EAST => Button::Preset(1),
            code::WEST => Button::Preset(2),
            code::NORTH => Button::Preset(3),
            code::LEFT_SHOULDER => Button::PreviousPreset,
            code::RIGHT_SHOULDER => Button::NextPreset,
            code::LEFT_TRIGGER if digital => Button::Hold(Move::ZoomOut),
            code::RIGHT_TRIGGER if digital => Button::Hold(Move::ZoomIn),
            code::SELECT | code::START => Button::Stop,
            code::DPAD_UP => Button::Hold(Move::Up),
            code::DPAD_DOWN => Button::Hold(Move::Down),
            code::DPAD_LEFT => Button::Hold(Move::Left),
            code::DPAD_RIGHT => Button::Hold(Move::Right),
            // A joystick: its trigger stops, the next four are presets.
            code::JOYSTICK if !gamepad => Button::Stop,
            k if !gamepad && (1..5).contains(&k.wrapping_sub(code::JOYSTICK)) => {
                Button::Preset(k - code::JOYSTICK - 1)
            }
            _ => Button::Unused,
        };
        // The kernel numbers the buttons from the first joystick one up,
        // then the ones before it.
        let first = key.iter().filter(|&&k| k >= code::JOYSTICK);
        let rest = key
            .iter()
            .filter(|k| (code::MISC..code::JOYSTICK).contains(k));
        Some(Self {
            axes,
            buttons: first.chain(rest).map(|&k| button(k)).collect(),
        })
    }
}

/// The user's choices, and the camera's presets by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    pub invert_pan: bool,
    pub invert_tilt: bool,
    /// Percent of a stick's travel that does nothing.
    pub dead_zone: i32,
    pub presets: Vec<String>,
}

/// One of the device's events (`struct js_event`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Event {
    axis: bool,
    /// The state when the device was opened, not a change.
    initial: bool,
    number: usize,
    value: i16,
}

const EVENT_SIZE: usize = 8;

impl Event {
    fn parse(b: [u8; EVENT_SIZE]) -> Option<Self> {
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

/// One axis or button that moves the camera.
#[derive(Clone, Copy, Default)]
struct Input {
    value: f32,
    /// The device has said where it is.
    heard: bool,
    /// It has been at rest since the device was opened (or the camera was
    /// stopped or sent to a preset): until then it moves nothing, so a
    /// stick already held, or stuck, does not.
    armed: bool,
}

/// Turns the device's events into Frigate's PTZ commands.
struct Driver {
    layout: Layout,
    options: Options,
    axes: Vec<Input>,
    buttons: Vec<Input>,
    /// What the camera was last told, and when it was last told to move.
    moving: Option<Move>,
    moved_at: Option<Instant>,
    heard_at: Instant,
    /// The preset last gone to with the shoulder buttons.
    preset: Option<usize>,
}

impl Driver {
    fn new(layout: Layout, options: Options, now: Instant) -> Self {
        Self {
            axes: vec![Input::default(); layout.axes.len()],
            buttons: vec![Input::default(); layout.buttons.len()],
            layout,
            options,
            moving: None,
            moved_at: None,
            heard_at: now,
            preset: None,
        }
    }

    fn dead_zone(&self) -> f32 {
        let percent = i16::try_from(self.options.dead_zone.clamp(5, 90)).unwrap_or(30);
        f32::from(percent) / 100.0
    }

    /// An event, and the commands it calls for.
    fn event(&mut self, e: Event, now: Instant) -> Vec<String> {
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
        if let Button::Hold(_) = button {
            return self.steer(now);
        }
        if e.initial || !pressed {
            return Vec::new();
        }
        let count = self.options.presets.len();
        match button {
            Button::Stop => {
                self.rest();
                // Even when it moves for some other reason.
                vec!["STOP".to_owned()]
            }
            Button::Preset(n) => self.go_to(n),
            Button::NextPreset if count > 0 => {
                let n = self.preset.map_or(0, |p| (p + 1) % count);
                self.go_to(n)
            }
            Button::PreviousPreset if count > 0 => {
                let n = self.preset.map_or(count - 1, |p| (p + count - 1) % count);
                self.go_to(n)
            }
            _ => Vec::new(),
        }
    }

    fn go_to(&mut self, n: usize) -> Vec<String> {
        let Some(name) = self.options.presets.get(n).cloned() else {
            return Vec::new();
        };
        self.preset = Some(n);
        let mut commands = self.halt();
        commands.push(format!("preset_{name}"));
        commands
    }

    /// Forget the move, and take nothing from the sticks until each has
    /// been at rest.
    fn rest(&mut self) {
        self.moving = None;
        let dead_zone = self.dead_zone();
        for input in self.axes.iter_mut().chain(&mut self.buttons) {
            input.armed = input.heard && input.value.abs() < dead_zone;
        }
    }

    /// Stop the camera, if it was told to move.
    fn halt(&mut self) -> Vec<String> {
        let moving = self.moving.is_some();
        self.rest();
        if moving {
            vec!["STOP".to_owned()]
        } else {
            Vec::new()
        }
    }

    /// Where the sticks and held buttons point, if past the dead zone.
    fn wanted(&self) -> Option<Move> {
        // How far each way, by the strongest input for it.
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
        let way = |value: f32, invert: bool, less: Move, more: Move| {
            let value = if invert { -value } else { value };
            (if value < 0.0 { less } else { more }, value.abs())
        };
        for (axis, input) in self.layout.axes.iter().zip(&self.axes) {
            if !input.armed {
                continue;
            }
            let v = input.value;
            // Up and away are negative.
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
            if let Button::Hold(m) = button {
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
            if now >= self.dead_zone() * KEEP && most < now * STRONGER {
                return Some(moving);
            }
        }
        (most >= self.dead_zone()).then_some(strongest)
    }

    /// Bring the camera in line with the sticks.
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
                self.moved_at = Some(now);
            }
        }
        commands
    }

    fn next_move_in(&self, now: Instant) -> Duration {
        self.moved_at.map_or(Duration::ZERO, |at| {
            BETWEEN_MOVES.saturating_sub(now.saturating_duration_since(at))
        })
    }

    /// Time has passed: a move that had to wait, or a device gone silent.
    fn tick(&mut self, now: Instant) -> Vec<String> {
        if self.moving.is_some() && now.saturating_duration_since(self.heard_at) >= SILENT {
            return self.halt();
        }
        self.steer(now)
    }

    /// How long until `tick` has something to do, if nothing happens.
    fn wait(&self, now: Instant) -> Option<Duration> {
        if self.moving.is_some() {
            Some(SILENT.saturating_sub(now.saturating_duration_since(self.heard_at)))
        } else if self.wanted().is_some() {
            Some(self.next_move_in(now))
        } else {
            None
        }
    }
}

/// What the camera's page says about the device.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// None is plugged in.
    Missing,
    /// One is, but this user may not read it.
    Denied,
    /// This one is in use.
    Ready(String),
}

/// Tells a reading thread to use other options, or to end.
pub struct Control {
    wake: EventFd,
    state: Mutex<(Options, bool)>,
}

impl Control {
    pub fn new(options: Options) -> nix::Result<Self> {
        Ok(Self {
            wake: EventFd::from_flags(EfdFlags::EFD_CLOEXEC | EfdFlags::EFD_NONBLOCK)?,
            state: Mutex::new((options, false)),
        })
    }

    pub fn set_options(&self, options: Options) {
        lock(&self.state).0 = options;
        let _ = self.wake.write(1);
    }

    /// Stop the camera, let go of the device and end.
    pub fn end(&self) {
        lock(&self.state).1 = true;
        let _ = self.wake.write(1);
    }
}

/// Where the devices are: `/`, or a tree standing in for it
/// (`PERCH_INPUT_ROOT`), for tests without a device.
pub fn root() -> PathBuf {
    std::env::var_os("PERCH_INPUT_ROOT").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

/// Open the first gamepad or joystick there is. By number: a sandbox may
/// let Perch open them but not list the directory.
fn open(root: &Path) -> Result<(File, Layout, String), Status> {
    let mut status = Status::Missing;
    for n in 0..32 {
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

/// Wait for the control, the device (if any) or `most` to pass; none for
/// as long as it takes.
fn wait(control: &Control, device: Option<&File>, most: Option<Duration>) {
    // A millisecond over, so what was waited for is due.
    let most = most.map_or(PollTimeout::NONE, |d| {
        PollTimeout::try_from(d + Duration::from_millis(1)).unwrap_or(PollTimeout::MAX)
    });
    let mut fds = vec![PollFd::new(control.wake.as_fd(), PollFlags::POLLIN)];
    if let Some(device) = device {
        fds.push(PollFd::new(device.as_fd(), PollFlags::POLLIN));
    }
    if poll(&mut fds, most).is_err_and(|e| e != nix::errno::Errno::EINTR) {
        std::thread::sleep(Duration::from_millis(100)); // rather than spin
    }
    let _ = control.wake.read();
}

/// The device's events since the last read; an error once it is gone.
fn read(device: &mut File) -> std::io::Result<Vec<Event>> {
    let mut buffer = [0; EVENT_SIZE * 64];
    match device.read(&mut buffer) {
        Ok(0) => Err(ErrorKind::UnexpectedEof.into()),
        Ok(n) => Ok(buffer[..n]
            .as_chunks()
            .0
            .iter()
            .filter_map(|b| Event::parse(*b))
            .collect()),
        Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
            Ok(Vec::new())
        }
        Err(e) => Err(e),
    }
}

/// Read a gamepad until told to end, sending the camera's commands and
/// saying which device is in use. Waits for one to be plugged in.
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
        let (options, end) = lock(&control.state).clone();
        if end {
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
                    wait(control, None, Some(LOOK_EVERY));
                }
            }
            continue;
        };
        if driver.options != options {
            // Not mid-move: an axis may now mean the other way.
            send_all(driver.halt());
            driver.options = options;
        }
        wait(control, Some(device), driver.wait(Instant::now()));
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
            wait(control, None, Some(LOOK_EVERY));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::{mpsc, Arc};

    /// A common gamepad's: X, Y, Z, RX, RY, RZ and a hat; eleven buttons.
    const PAD_ABS: &str = "3003f";
    const PAD_KEY: &str = "7cdb000000000000 0 0 0 0";
    /// Bluetooth ones often have the triggers on GAS and BRAKE, and the
    /// second stick on Z and RZ.
    const GAS_ABS: &str = "30627";
    /// A joystick: X, Y, RZ (twist), THROTTLE and a hat; twelve buttons.
    const STICK_ABS: &str = "30063";
    const STICK_KEY: &str = "fff00000000 0 0 0 0";

    fn driver(abs: &str, key: &str) -> (Driver, Instant) {
        let now = Instant::now();
        let options = Options {
            dead_zone: 30,
            presets: ["gate", "street", "drive"].map(str::to_owned).to_vec(),
            ..Options::default()
        };
        let mut d = Driver::new(Layout::new(abs, key).unwrap(), options, now);
        // What the kernel says first: everything at rest.
        for number in 0..d.axes.len() {
            let trigger = matches!(
                d.layout.axes[number],
                Axis::ZoomInTrigger | Axis::ZoomOutTrigger
            );
            let value = if trigger { -32767 } else { 0 };
            assert_eq!(d.event(axis(number, value), now), NOTHING);
        }
        for number in 0..d.buttons.len() {
            assert_eq!(d.event(button(number, false), now), NOTHING);
        }
        (d, now)
    }

    fn axis(number: usize, value: i16) -> Event {
        Event {
            axis: true,
            initial: false,
            number,
            value,
        }
    }

    fn button(number: usize, pressed: bool) -> Event {
        Event {
            axis: false,
            initial: false,
            number,
            value: i16::from(pressed),
        }
    }

    const LATER: Duration = Duration::from_secs(1);
    /// No commands.
    const NOTHING: [&str; 0] = [];

    #[test]
    fn reads_capabilities() {
        assert_eq!(bits("3 0"), [64, 65]);
        assert_eq!(bits("8000000000000001"), [0, 63]);
        assert_eq!(bits("nonsense"), Vec::<usize>::new());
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
        let gas = Layout::new(GAS_ABS, PAD_KEY).unwrap();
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
        let stick = Layout::new(STICK_ABS, STICK_KEY).unwrap();
        assert_eq!(stick.axes[2], Axis::Zoom);
        assert_eq!(stick.axes[3], Axis::Unused);
        assert_eq!(stick.buttons[0], Button::Stop);
        assert_eq!(stick.buttons[1], Button::Preset(0));
        assert_eq!(stick.buttons[5], Button::Unused);
        // A mouse, a keyboard, nothing.
        assert_eq!(Layout::new("3", "1f0000 0 0 0 0"), None);
        assert_eq!(Layout::new("0", "fffffffffffffffe"), None);
        assert_eq!(Layout::new("", ""), None);
    }

    #[test]
    fn parses_events() {
        let [low, high] = (-32767i16).to_ne_bytes();
        let e = Event::parse([1, 2, 3, 4, low, high, 0x82, 5]).unwrap();
        assert!(e.axis && e.initial);
        assert_eq!((e.number, e.value), (5, -32767));
        assert_eq!(Event::parse([0; 8]), None);
    }

    #[test]
    fn moves_while_the_stick_is_held_and_stops_at_rest() {
        let (mut d, t) = driver(PAD_ABS, PAD_KEY);
        assert_eq!(d.event(axis(0, 8000), t), NOTHING, "in the dead zone");
        assert_eq!(d.event(axis(0, -20000), t), ["MOVE_LEFT"]);
        assert_eq!(d.event(axis(0, -32767), t), NOTHING, "once is enough");
        // A little less than the dead zone does not flicker.
        assert_eq!(d.event(axis(0, -9000), t), NOTHING);
        assert_eq!(d.event(axis(0, -1000), t), ["STOP"]);
        assert_eq!(d.halt(), NOTHING, "already stopped");
    }

    #[test]
    fn one_direction_at_a_time() {
        let (mut d, t) = driver(PAD_ABS, PAD_KEY);
        assert_eq!(d.event(axis(1, -20000), t), ["MOVE_UP"]);
        assert_eq!(d.event(axis(0, 21000), t), NOTHING, "not much stronger");
        // Much stronger: the other way, once some time has passed.
        assert_eq!(d.event(axis(0, 32767), t), ["STOP"]);
        assert!(!d.wait(t).unwrap().is_zero());
        assert_eq!(d.tick(t + LATER), ["MOVE_RIGHT"]);
        assert_eq!(d.event(axis(0, 0), t + LATER), ["STOP"]);
        // The first is still held.
        assert_eq!(d.tick(t + LATER * 2), ["MOVE_UP"]);
    }

    #[test]
    fn zooms_with_triggers_or_the_second_stick() {
        let (mut d, t) = driver(PAD_ABS, PAD_KEY);
        assert_eq!(d.event(axis(5, 20000), t), ["ZOOM_IN"]);
        assert_eq!(d.event(axis(5, -32767), t), ["STOP"]);
        assert_eq!(d.event(axis(2, 20000), t + LATER), ["ZOOM_OUT"]);
        assert_eq!(d.event(axis(2, -32767), t + LATER), ["STOP"]);
        assert_eq!(d.event(axis(4, -32767), t + LATER * 2), ["ZOOM_IN"]);
        assert_eq!(d.event(axis(4, 0), t + LATER * 2), ["STOP"]);
    }

    #[test]
    fn inverts_axes() {
        let (mut d, t) = driver(PAD_ABS, PAD_KEY);
        d.options.invert_pan = true;
        d.options.invert_tilt = true;
        assert_eq!(d.event(axis(6, -32767), t), ["MOVE_RIGHT"]);
        assert_eq!(d.event(axis(6, 0), t), ["STOP"]);
        assert_eq!(d.event(axis(1, -32767), t + LATER), ["MOVE_DOWN"]);
    }

    #[test]
    fn presets_and_stop() {
        let (mut d, t) = driver(PAD_ABS, PAD_KEY);
        assert_eq!(d.event(button(1, true), t), ["preset_street"]);
        assert_eq!(d.event(button(1, false), t), NOTHING);
        assert_eq!(d.event(button(3, true), t).len(), 1);
        assert_eq!(d.event(button(2, true), t), NOTHING, "no fourth preset");
        // Shoulders step through them from the last one.
        assert_eq!(d.event(button(5, true), t), ["preset_gate"]);
        assert_eq!(d.event(button(4, true), t), ["preset_drive"]);
        // A preset or stop takes over from a held stick until it is let go.
        assert_eq!(d.event(axis(0, 32767), t), ["MOVE_RIGHT"]);
        assert_eq!(d.event(button(0, true), t), ["STOP", "preset_gate"]);
        assert_eq!(d.event(axis(0, 32000), t + LATER), NOTHING);
        assert_eq!(d.event(button(7, true), t + LATER), ["STOP"]);
        assert_eq!(d.event(axis(0, 0), t + LATER), NOTHING);
        assert_eq!(d.event(axis(0, 32000), t + LATER), ["MOVE_RIGHT"]);
    }

    #[test]
    fn a_stick_held_when_opened_moves_nothing_until_let_go() {
        let now = Instant::now();
        let layout = Layout::new(PAD_ABS, PAD_KEY).unwrap();
        let mut d = Driver::new(layout, Options::default(), now);
        let held = Event {
            initial: true,
            ..axis(0, 32767)
        };
        assert_eq!(d.event(held, now), NOTHING);
        assert_eq!(d.event(axis(0, 30000), now), NOTHING);
        assert_eq!(d.event(axis(0, 0), now), NOTHING);
        assert_eq!(d.event(axis(0, 30000), now), ["MOVE_RIGHT"]);
        // A button held when it was opened is not a press.
        let held = Event {
            initial: true,
            ..button(7, true)
        };
        assert_eq!(d.event(held, now), NOTHING);
    }

    #[test]
    fn a_change_of_settings_does_not_free_a_stick_not_heard_from() {
        let now = Instant::now();
        let mut d = Driver::new(
            Layout::new(PAD_ABS, PAD_KEY).unwrap(),
            Options::default(),
            now,
        );
        // The presets arrive before the device has said where it is.
        assert_eq!(d.halt(), NOTHING);
        assert_eq!(d.event(axis(0, 32000), now), NOTHING);
        assert_eq!(d.event(axis(0, 0), now), NOTHING);
        assert_eq!(d.event(axis(0, 32000), now), ["MOVE_RIGHT"]);
    }

    #[test]
    fn a_silent_device_stops_the_camera() {
        let (mut d, t) = driver(PAD_ABS, PAD_KEY);
        assert_eq!(d.event(axis(0, 32767), t), ["MOVE_RIGHT"]);
        assert_eq!(d.wait(t), Some(SILENT));
        assert_eq!(d.tick(t + SILENT / 2), NOTHING);
        assert_eq!(d.tick(t + SILENT), ["STOP"]);
        assert_eq!(d.tick(t + SILENT * 2), NOTHING);
        assert_eq!(d.wait(t + SILENT * 2), None);
    }

    /// Whatever the device says, the camera is only told to move after a
    /// stop, and `halt` always leaves it stopped.
    #[test]
    fn random_events_never_leave_it_moving() {
        let mut seed = 7u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            seed >> 16
        };
        for (abs, key) in [
            (PAD_ABS, PAD_KEY),
            (GAS_ABS, PAD_KEY),
            (STICK_ABS, STICK_KEY),
        ] {
            let (mut d, mut now) = driver(abs, key);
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
                let commands = d.event(Event::parse(raw).unwrap(), now);
                check(commands);
                if next().is_multiple_of(50) {
                    let commands = d.halt();
                    assert!(!check(commands));
                }
            }
        }
    }

    /// A stand-in for /dev and /sys with one gamepad, its events a pipe.
    fn fake(name: &str) -> PathBuf {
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
        let root = fake("gamepad");
        let device = root.join("dev/input/js0");
        // Read and write: opening does not wait for the other end.
        let plug = || File::options().read(true).write(true).open(&device);
        let mut pipe = plug().unwrap();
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
        // Plugged in again, then the page is left.
        let mut pipe = plug().unwrap();
        assert_eq!(statuses.recv_timeout(wait).unwrap(), ready);
        write(&mut pipe, 1, 0);
        write(&mut pipe, 1, 32767);
        assert_eq!(commands.recv_timeout(wait).unwrap(), "MOVE_DOWN");
        control.end();
        assert_eq!(commands.recv_timeout(wait).unwrap(), "STOP");
        thread.join().unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }
}
