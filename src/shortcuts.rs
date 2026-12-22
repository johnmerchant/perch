//! System-wide keyboard shortcuts, which the user assigns in their desktop's
//! settings; Perch suggests no keys of its own. Two services do this:
//!
//! - Plasma's (`org.kde.kglobalaccel`), which lists Perch's actions in
//!   System Settings with no questions asked;
//! - the desktop portal (`org.freedesktop.portal.GlobalShortcuts`), in a
//!   sandbox and on other desktops, which asks the user about new ones.
//!
//! Both are spoken to over D-Bus, with the crate the secret store already
//! uses, on one thread that sleeps until the bus or Perch has something for
//! it. There is no thread, and no connection, while shortcuts are off.

// Waiting on the connection takes its file descriptor, which the crate gives
// as a number: the one `unsafe` block, in `wait`, says why it is good.
#![allow(unsafe_code)]

use dbus::arg::{PropMap, RefArg, Variant};
use dbus::channel::{BusType, Channel};
use dbus::{Message, Path};
use nix::poll::{poll, PollFd, PollFlags, PollTimeout};
use nix::sys::eventfd::{EfdFlags, EventFd};
use std::os::fd::{AsFd, BorrowedFd};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

/// Perch's name to the shortcut services: its desktop file's.
const APP: &str = "dev.johnmerchant.Perch";

/// Something a key can do.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    /// Kept with the user's key: never change one.
    pub id: String,
    /// Shown in the settings.
    pub name: String,
}

const SHOW_HIDE: &str = "show-hide";
const PAUSE: &str = "pause-notifications";
const CAMERA: &str = "camera-";

/// Perch's actions: showing its window, pausing, and each camera's pop-up,
/// from (camera, name) pairs.
pub fn actions(show: &str, pause: &str, cameras: &[(String, String)]) -> Vec<Action> {
    let action = |id: &str, name: &str| Action {
        id: id.to_owned(),
        name: name.to_owned(),
    };
    let mut all = vec![action(SHOW_HIDE, show), action(PAUSE, pause)];
    all.extend(
        cameras
            .iter()
            .filter(|(camera, _)| crate::instance::valid_argument(camera))
            .map(|(camera, name)| action(&format!("{CAMERA}{camera}"), name)),
    );
    all
}

/// An action as a tray command (`instance::COMMANDS`) and its argument.
pub fn command(id: &str) -> Option<(&'static str, &str)> {
    match id {
        SHOW_HIDE => Some(("toggle", "")),
        PAUSE => Some(("pausetoggle", "")),
        _ => id.strip_prefix(CAMERA).map(|camera| ("popup", camera)),
    }
}

#[derive(Debug, PartialEq)]
pub enum Told {
    /// Who looks after the keys now.
    Service(Service),
    /// An action's key was pressed; with a token to raise a window, or "".
    Pressed { id: String, token: String },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Service {
    Plasma,
    Portal,
    /// Nobody: this desktop has no global shortcuts.
    None,
}

struct Wanted {
    actions: Vec<Action>,
    stop: bool,
}

/// The thread that keeps the actions registered.
pub struct Shortcuts {
    wanted: Arc<Mutex<Wanted>>,
    wake: Arc<EventFd>,
    done: mpsc::Receiver<()>,
}

impl Shortcuts {
    /// Register `actions` on the session bus, or the one at `address`.
    pub fn start(
        address: Option<String>,
        sandboxed: bool,
        actions: Vec<Action>,
        tell: impl Fn(Told) + Send + 'static,
    ) -> std::io::Result<Self> {
        let wake = Arc::new(EventFd::from_flags(
            EfdFlags::EFD_CLOEXEC | EfdFlags::EFD_NONBLOCK,
        )?);
        let woken = Arc::clone(&wake);
        let wanted = Arc::new(Mutex::new(Wanted {
            actions,
            stop: false,
        }));
        let (finished, done) = mpsc::channel::<()>();
        let shared = Arc::clone(&wanted);
        std::thread::Builder::new()
            .name("shortcuts".into())
            .spawn(move || {
                if let Err(e) = run(address, sandboxed, &shared, &woken, &tell) {
                    log::warn!("global shortcuts: {e}");
                    tell(Told::Service(Service::None));
                }
                drop(finished);
            })?;
        Ok(Self { wanted, wake, done })
    }

    pub fn set(&self, actions: Vec<Action>) {
        crate::sync::lock(&self.wanted).actions = actions;
        self.nudge();
    }

    fn nudge(&self) {
        let _ = self.wake.write(1);
    }

    /// Give the keys back, keeping what the user assigned for next time.
    pub fn stop(self) {
        crate::sync::lock(&self.wanted).stop = true;
        self.nudge();
        // Not long: the thread only sends its goodbyes.
        let _ = self.done.recv_timeout(Duration::from_millis(500));
    }
}

type Fault = Box<dyn std::error::Error + Send + Sync>;

/// One of the two services, with Perch's actions registered.
enum Keys {
    Plasma(Plasma),
    Portal(Portal),
}

fn run(
    address: Option<String>,
    sandboxed: bool,
    wanted: &Mutex<Wanted>,
    woken: &EventFd,
    tell: &impl Fn(Told),
) -> Result<(), Fault> {
    let mut bus = match address {
        Some(address) => {
            let mut bus = Channel::open_private(&address)?;
            bus.register()?;
            bus
        }
        None => Channel::get_private(BusType::Session)?,
    };
    bus.set_watch_enabled(true);
    let bus = bus;
    let mut keys = if !sandboxed && has_owner(&bus, PLASMA) {
        tell(Told::Service(Service::Plasma));
        Keys::Plasma(Plasma::new(&bus)?)
    } else {
        let portal = Portal::new(&bus, sandboxed)?;
        tell(Told::Service(Service::Portal));
        Keys::Portal(portal)
    };
    loop {
        let (actions, stop) = {
            let wanted = crate::sync::lock(wanted);
            (wanted.actions.clone(), wanted.stop)
        };
        if stop {
            match &mut keys {
                Keys::Plasma(p) => p.release(&bus),
                Keys::Portal(p) => p.close(&bus),
            }
            bus.flush();
            return Ok(());
        }
        match &mut keys {
            Keys::Plasma(p) => p.sync(&bus, &actions)?,
            Keys::Portal(p) => p.sync(&bus, &actions)?,
        }
        // Calls above may have read signals too: all of them, then wait.
        bus.read_write(Some(Duration::ZERO))
            .map_err(|()| "the session bus went away")?;
        let mut heard = false;
        while let Some(message) = bus.pop_message() {
            heard = true;
            let pressed = match &mut keys {
                Keys::Plasma(p) => p.hear(&message),
                Keys::Portal(p) => p.hear(&bus, &message)?,
            };
            if let Some(pressed) = pressed {
                tell(pressed);
            }
        }
        if !heard {
            wait(&bus, woken)?;
        }
    }
}

/// Sleep until the bus has something, or Perch does.
fn wait(bus: &Channel, woken: &EventFd) -> Result<(), Fault> {
    let watch = bus.watch();
    let mut flags = PollFlags::POLLIN;
    if watch.write {
        flags |= PollFlags::POLLOUT;
    }
    // SAFETY: the connection's own socket, open for as long as `bus` is, and
    // `bus` is borrowed until this function ends.
    let socket = unsafe { BorrowedFd::borrow_raw(watch.fd) };
    let mut fds = [
        PollFd::new(socket, flags),
        PollFd::new(woken.as_fd(), PollFlags::POLLIN),
    ];
    match poll(&mut fds, PollTimeout::NONE) {
        Ok(_) | Err(nix::errno::Errno::EINTR) => {}
        Err(e) => return Err(e.into()),
    }
    // Woken: the loop looks at what is wanted next.
    let _ = woken.read();
    Ok(())
}

const BUS: &str = "org.freedesktop.DBus";
/// How long a service may take to answer; none of these calls waits for the
/// user.
const PATIENCE: Duration = Duration::from_secs(5);

fn call(bus: &Channel, message: Message) -> Result<Message, dbus::Error> {
    bus.send_with_reply_and_block(message, PATIENCE)
}

fn method(to: &str, path: &str, interface: &str, name: &str) -> Result<Message, Fault> {
    Message::new_method_call(to, path, interface, name).map_err(Into::into)
}

fn has_owner(bus: &Channel, name: &str) -> bool {
    method(BUS, "/org/freedesktop/DBus", BUS, "NameHasOwner")
        .ok()
        .and_then(|m| call(bus, m.append1(name)).ok())
        .and_then(|r| r.get1::<bool>())
        .unwrap_or(false)
}

/// Hear the signals that match `rule`.
fn subscribe(bus: &Channel, rule: &str) -> Result<(), Fault> {
    let m = method(BUS, "/org/freedesktop/DBus", BUS, "AddMatch")?.append1(rule);
    call(bus, m)?;
    Ok(())
}

fn is_signal(message: &Message, interface: &str, member: &str) -> bool {
    message.interface().is_some_and(|i| &*i == interface)
        && message.member().is_some_and(|m| &*m == member)
}

// ---- Plasma -----------------------------------------------------------------

const PLASMA: &str = "org.kde.kglobalaccel";
const PLASMA_ACTIONS: &str = "org.kde.KGlobalAccel";
const PLASMA_COMPONENT: &str = "org.kde.kglobalaccel.Component";
/// `setShortcutKeys`: the action's owner is here to hear it.
const SET_PRESENT: u32 = 2;
/// `setShortcutKeys`: these are the default keys.
const IS_DEFAULT: u32 = 8;

/// A `QKeySequence` on the bus.
type KeySequence = (Vec<i32>,);

struct Plasma {
    registered: Vec<Action>,
}

/// An action to Plasma: component, action, and both as shown.
fn plasma_id(action: &Action) -> Vec<String> {
    [APP, &action.id, "Perch", &action.name]
        .map(str::to_owned)
        .to_vec()
}

impl Plasma {
    fn new(bus: &Channel) -> Result<Self, Fault> {
        // Its object path is made from the component's name.
        let path = format!("/component/{}", APP.replace('.', "_"));
        subscribe(
            bus,
            &format!("type='signal',sender='{PLASMA}',interface='{PLASMA_COMPONENT}',path='{path}',member='globalShortcutPressed'"),
        )?;
        // KWin runs it, and may be restarted.
        subscribe(
            bus,
            &format!("type='signal',sender='{BUS}',interface='{BUS}',member='NameOwnerChanged',arg0='{PLASMA}'"),
        )?;
        Ok(Self {
            registered: Vec::new(),
        })
    }

    fn sync(&mut self, bus: &Channel, wanted: &[Action]) -> Result<(), Fault> {
        if self.registered == wanted {
            return Ok(());
        }
        let gone: Vec<Action> = self
            .registered
            .iter()
            .filter(|r| !wanted.iter().any(|w| w.id == r.id))
            .cloned()
            .collect();
        for action in gone {
            Self::set_inactive(bus, &action);
        }
        for action in wanted.iter().filter(|w| !self.registered.contains(w)) {
            let id = plasma_id(action);
            let request = |name| method(PLASMA, "/kglobalaccel", PLASMA_ACTIONS, name);
            call(bus, request("doRegister")?.append1(&id))?;
            // No keys: Plasma answers with the ones the user assigned, if
            // any, and uses those.
            let none = Vec::<KeySequence>::new();
            let keys =
                |flags| Ok::<_, Fault>(request("setShortcutKeys")?.append3(&id, &none, flags));
            call(bus, keys(IS_DEFAULT)?)?;
            call(bus, keys(SET_PRESENT)?)?;
        }
        self.registered = wanted.to_vec();
        Ok(())
    }

    /// Give up an action's key, but let Plasma remember it.
    fn set_inactive(bus: &Channel, action: &Action) {
        if let Ok(m) = method(PLASMA, "/kglobalaccel", PLASMA_ACTIONS, "setInactive") {
            let mut m = m.append1(plasma_id(action));
            m.set_no_reply(true);
            m.set_auto_start(false);
            let _ = bus.send(m);
        }
    }

    fn release(&mut self, bus: &Channel) {
        for action in self.registered.drain(..) {
            Self::set_inactive(bus, &action);
        }
    }

    fn hear(&mut self, message: &Message) -> Option<Told> {
        if is_signal(message, BUS, "NameOwnerChanged") {
            if let Ok((name, _, owner)) = message.read3::<String, String, String>() {
                if name == PLASMA && !owner.is_empty() {
                    // A new one knows nothing of Perch: register again.
                    self.registered.clear();
                }
            }
            return None;
        }
        if !is_signal(message, PLASMA_COMPONENT, "globalShortcutPressed") {
            return None;
        }
        let (_, id, _) = message.read3::<String, String, i64>().ok()?;
        self.registered
            .iter()
            .any(|a| a.id == id)
            .then_some(Told::Pressed {
                id,
                token: String::new(),
            })
    }
}

// ---- The portal ---------------------------------------------------------------

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const PORTAL_SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";
const PORTAL_REQUEST: &str = "org.freedesktop.portal.Request";

struct Portal {
    /// The session, once made: it takes one list of actions, once.
    session: Option<Path<'static>>,
    /// The actions the session was made for.
    asked: Vec<Action>,
    /// The request whose answer is awaited.
    pending: Option<Path<'static>>,
    serial: u32,
}

fn options(entries: &[(&str, String)]) -> PropMap {
    entries
        .iter()
        .map(|(key, value)| {
            let value: Box<dyn RefArg> = Box::new(value.clone());
            ((*key).to_owned(), Variant(value))
        })
        .collect()
}

impl Portal {
    fn new(bus: &Channel, sandboxed: bool) -> Result<Self, Fault> {
        // Say who this is, first of all; in a sandbox the portal knows. An
        // older portal lacks this and works it out itself.
        if !sandboxed {
            let hello = method(
                PORTAL,
                PORTAL_PATH,
                "org.freedesktop.host.portal.Registry",
                "Register",
            )?;
            let _ = call(bus, hello.append2(APP, PropMap::new()));
        }
        let version = method(
            PORTAL,
            PORTAL_PATH,
            "org.freedesktop.DBus.Properties",
            "Get",
        )?
        .append2(PORTAL_SHORTCUTS, "version");
        call(bus, version).map_err(|_| "this desktop has none")?;
        subscribe(
            bus,
            &format!(
                "type='signal',sender='{PORTAL}',interface='{PORTAL_REQUEST}',member='Response'"
            ),
        )?;
        subscribe(
            bus,
            &format!(
                "type='signal',sender='{PORTAL}',interface='{PORTAL_SHORTCUTS}',member='Activated'"
            ),
        )?;
        Ok(Self {
            session: None,
            asked: Vec::new(),
            pending: None,
            serial: 0,
        })
    }

    fn token(&mut self) -> String {
        self.serial += 1;
        format!("perch{}", self.serial)
    }

    fn sync(&mut self, bus: &Channel, wanted: &[Action]) -> Result<(), Fault> {
        // It asks the user, so not before the cameras are known, nor again
        // while they are away.
        if self.pending.is_some()
            || self.asked == wanted
            || !wanted.iter().any(|a| a.id.starts_with(CAMERA))
        {
            return Ok(());
        }
        self.close(bus);
        self.asked = wanted.to_vec();
        let options = options(&[
            ("handle_token", self.token()),
            ("session_handle_token", self.token()),
        ]);
        let m = method(PORTAL, PORTAL_PATH, PORTAL_SHORTCUTS, "CreateSession")?.append1(options);
        self.pending = call(bus, m)?.get1::<Path>().map(Path::into_static);
        Ok(())
    }

    fn close(&mut self, bus: &Channel) {
        if let Some(session) = self.session.take() {
            if let Ok(m) = method(PORTAL, &session, "org.freedesktop.portal.Session", "Close") {
                let mut m = m;
                m.set_no_reply(true);
                let _ = bus.send(m);
            }
        }
    }

    fn hear(&mut self, bus: &Channel, message: &Message) -> Result<Option<Told>, Fault> {
        if is_signal(message, PORTAL_REQUEST, "Response") {
            if self.pending.is_some() && message.path().map(Path::into_static) == self.pending {
                self.pending = None;
                self.answered(bus, message)?;
            }
            return Ok(None);
        }
        if !is_signal(message, PORTAL_SHORTCUTS, "Activated") {
            return Ok(None);
        }
        let Ok((session, id, _, options)) = message.read4::<Path, String, u64, PropMap>() else {
            return Ok(None);
        };
        if Some(&session.into_static()) != self.session.as_ref() {
            return Ok(None);
        }
        let token = options
            .get("activation_token")
            .and_then(|t| t.0.as_str())
            .unwrap_or("")
            .to_owned();
        Ok(self
            .asked
            .iter()
            .any(|a| a.id == id)
            .then_some(Told::Pressed { id, token }))
    }

    /// The portal answered: to a new session with its name, to the list of
    /// actions once the user has chosen keys for them (or not).
    fn answered(&mut self, bus: &Channel, message: &Message) -> Result<(), Fault> {
        let (code, results) = message.read2::<u32, PropMap>()?;
        if code != 0 {
            log::info!("global shortcuts: not assigned");
            return Ok(());
        }
        if self.session.is_some() {
            return Ok(());
        }
        let Some(session) = results
            .get("session_handle")
            .and_then(|s| s.0.as_str())
            .and_then(|s| Path::new(s).ok())
        else {
            return Err("the portal gave no session".into());
        };
        let session = session.into_static();
        let shortcuts: Vec<(String, PropMap)> = self
            .asked
            .iter()
            .map(|a| (a.id.clone(), options(&[("description", a.name.clone())])))
            .collect();
        let mut m = method(PORTAL, PORTAL_PATH, PORTAL_SHORTCUTS, "BindShortcuts")?;
        m.append_all((
            session.clone(),
            shortcuts,
            "",
            options(&[("handle_token", self.token())]),
        ));
        self.session = Some(session);
        self.pending = call(bus, m)?.get1::<Path>().map(Path::into_static);
        Ok(())
    }
}

/// Perch runs in a Flatpak or a Snap, where only the portal can be reached.
pub fn sandboxed() -> bool {
    std::path::Path::new("/.flatpak-info").exists() || std::env::var_os("SNAP").is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};

    fn cameras(names: &[&str]) -> Vec<Action> {
        let listed: Vec<(String, String)> = names
            .iter()
            .map(|n| ((*n).to_owned(), format!("Show {n}")))
            .collect();
        actions("Show", "Pause", &listed)
    }

    #[test]
    fn actions_and_their_commands() {
        let all = cameras(&["front_door", "bad name"]);
        let ids: Vec<&str> = all.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(
            ids,
            ["show-hide", "pause-notifications", "camera-front_door"]
        );
        assert_eq!(command("show-hide"), Some(("toggle", "")));
        assert_eq!(command("pause-notifications"), Some(("pausetoggle", "")));
        assert_eq!(command("camera-front_door"), Some(("popup", "front_door")));
        assert_eq!(command("other"), None);
        for (name, argument) in all.iter().filter_map(|a| command(&a.id)) {
            assert!(crate::instance::COMMANDS.contains(&name));
            assert!(crate::instance::valid_argument(argument));
        }
    }

    /// A session bus of the test's own, never the user's.
    struct Bus {
        daemon: Child,
        address: String,
        _config: tempdir::Dir,
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
    }

    mod tempdir {
        pub struct Dir(pub std::path::PathBuf);
        impl Dir {
            pub fn new(name: &str) -> Self {
                let dir = std::env::temp_dir().join(format!("perch-{}-{name}", std::process::id()));
                std::fs::create_dir_all(&dir).unwrap();
                Self(dir)
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    impl Bus {
        /// None where there is no dbus-daemon to run (a package build).
        fn new(name: &str) -> Option<Self> {
            let dir = tempdir::Dir::new(name);
            let config = dir.0.join("bus.conf");
            std::fs::write(
                &config,
                format!(
                    "<busconfig><type>session</type><listen>unix:dir={}</listen>\
                     <policy context=\"default\"><allow send_destination=\"*\"/>\
                     <allow receive_sender=\"*\"/><allow own=\"*\"/></policy></busconfig>",
                    dir.0.display()
                ),
            )
            .unwrap();
            let mut daemon = Command::new("dbus-daemon")
                .arg(format!("--config-file={}", config.display()))
                .args(["--nofork", "--print-address"])
                .stdout(Stdio::piped())
                .spawn()
                .map_err(|e| eprintln!("skipped: no dbus-daemon: {e}"))
                .ok()?;
            let mut address = String::new();
            BufReader::new(daemon.stdout.take().unwrap())
                .read_line(&mut address)
                .unwrap();
            Some(Self {
                daemon,
                address: address.trim().to_owned(),
                _config: dir,
            })
        }

        /// A service named `name` that answers calls with `answer` (its
        /// reply and any signals), until the bus goes, and tells of each.
        fn serve(
            &self,
            name: &str,
            answer: impl Fn(&Message) -> Vec<Message> + Send + 'static,
        ) -> mpsc::Receiver<String> {
            let mut bus = Channel::open_private(&self.address).unwrap();
            bus.register().unwrap();
            let own = method(BUS, "/org/freedesktop/DBus", BUS, "RequestName")
                .unwrap()
                .append2(name, 4u32);
            call(&bus, own).unwrap();
            let (tell, told) = mpsc::channel();
            std::thread::spawn(move || loop {
                if bus.read_write(Some(Duration::from_millis(50))).is_err() {
                    return;
                }
                while let Some(m) = bus.pop_message() {
                    if m.msg_type() != dbus::MessageType::MethodCall {
                        continue;
                    }
                    let what = m.member().map(|n| n.to_string()).unwrap_or_default();
                    let on = m
                        .get1::<Vec<String>>()
                        .and_then(|id| id.get(1).cloned())
                        .unwrap_or_default();
                    for reply in answer(&m) {
                        let _ = bus.send(reply);
                    }
                    bus.flush();
                    let _ = tell.send(format!("{what} {on}").trim().to_owned());
                }
            });
            told
        }
    }

    const SOON: Duration = Duration::from_secs(10);

    fn until(told: &mpsc::Receiver<String>, what: &str) {
        loop {
            let heard = told.recv_timeout(SOON);
            assert!(heard.is_ok(), "never heard {what}");
            if heard.unwrap() == what {
                return;
            }
        }
    }

    fn pressed(id: &str, token: &str) -> Told {
        Told::Pressed {
            id: id.into(),
            token: token.into(),
        }
    }

    #[test]
    fn plasma_registers_hears_keys_and_gives_them_back() {
        let Some(bus) = Bus::new("plasma") else {
            return;
        };
        let calls = bus.serve(PLASMA, |m| {
            let reply = m.method_return();
            if &*m.member().unwrap() != "setShortcutKeys" {
                return vec![reply];
            }
            // Perch proposes no keys of its own.
            let (id, keys, flags) = m.read3::<Vec<String>, Vec<KeySequence>, u32>().unwrap();
            assert_eq!(keys, Vec::<KeySequence>::new());
            assert_eq!(id[0], APP);
            let mut out = vec![reply.append1(keys)];
            if flags == SET_PRESENT && id[1].starts_with(CAMERA) {
                let path = "/component/dev_johnmerchant_Perch";
                let signal = |action: &str| {
                    Message::new_signal(path, PLASMA_COMPONENT, "globalShortcutPressed")
                        .unwrap()
                        .append3(APP, action, 5i64)
                };
                out.push(signal("not-perchs"));
                out.push(signal(&id[1]));
            }
            out
        });
        let (tell, told) = mpsc::channel();
        let keys = Shortcuts::start(
            Some(bus.address.clone()),
            false,
            cameras(&["front"]),
            move |t| drop(tell.send(t)),
        )
        .unwrap();
        assert_eq!(told.recv_timeout(SOON), Ok(Told::Service(Service::Plasma)));
        until(&calls, "doRegister show-hide");
        assert_eq!(told.recv_timeout(SOON), Ok(pressed("camera-front", "")));
        // Another server's cameras: the old one's key is given back, not
        // forgotten ("unregister").
        keys.set(cameras(&["yard"]));
        until(&calls, "setInactive camera-front");
        assert_eq!(told.recv_timeout(SOON), Ok(pressed("camera-yard", "")));
        keys.stop();
        until(&calls, "setInactive camera-yard");
    }

    #[test]
    fn the_portal_asks_once_the_cameras_are_known() {
        let Some(bus) = Bus::new("portal") else {
            return;
        };
        let session = "/org/freedesktop/portal/desktop/session/1/perch";
        let calls = bus.serve(PORTAL, move |m| {
            let reply = m.method_return();
            let asked = "/org/freedesktop/portal/desktop/request/1/perch";
            let answer = |results: PropMap| {
                Message::new_signal(asked, PORTAL_REQUEST, "Response")
                    .unwrap()
                    .append2(0u32, results)
            };
            match &*m.member().unwrap() {
                "Get" => vec![reply.append1(Variant(2u32))],
                "CreateSession" => vec![
                    reply.append1(Path::new(asked).unwrap()),
                    answer(options(&[("session_handle", session.to_owned())])),
                ],
                "BindShortcuts" => {
                    let (_, list) = m.read2::<Path, Vec<(String, PropMap)>>().unwrap();
                    let (id, about) = list.last().unwrap();
                    assert!(!about.contains_key("preferred_trigger"));
                    let press = |session: &str| {
                        Message::new_signal(PORTAL_PATH, PORTAL_SHORTCUTS, "Activated")
                            .unwrap()
                            .append3(Path::new(session.to_owned()).unwrap(), id, 5u64)
                            .append1(options(&[("activation_token", "tok".to_owned())]))
                    };
                    vec![
                        reply.append1(Path::new(asked).unwrap()),
                        answer(PropMap::new()),
                        press("/someone/elses"),
                        press(session),
                    ]
                }
                _ => vec![reply],
            }
        });
        let (tell, told) = mpsc::channel();
        // No org.kde.kglobalaccel on this bus.
        let keys = Shortcuts::start(Some(bus.address.clone()), false, cameras(&[]), move |t| {
            drop(tell.send(t));
        })
        .unwrap();
        assert_eq!(told.recv_timeout(SOON), Ok(Told::Service(Service::Portal)));
        until(&calls, "Get");
        assert!(calls.recv_timeout(Duration::from_millis(300)).is_err());
        keys.set(cameras(&["front"]));
        assert_eq!(told.recv_timeout(SOON), Ok(pressed("camera-front", "tok")));
        keys.set(cameras(&["yard"]));
        until(&calls, "Close");
        assert_eq!(told.recv_timeout(SOON), Ok(pressed("camera-yard", "tok")));
        keys.stop();
        until(&calls, "Close");
    }

    #[test]
    fn a_desktop_without_either_says_so() {
        let Some(bus) = Bus::new("neither") else {
            return;
        };
        let (tell, told) = mpsc::channel();
        let keys = Shortcuts::start(
            Some(bus.address.clone()),
            false,
            cameras(&["a"]),
            move |t| {
                drop(tell.send(t));
            },
        )
        .unwrap();
        assert_eq!(told.recv_timeout(SOON), Ok(Told::Service(Service::None)));
        keys.stop();
    }
}
