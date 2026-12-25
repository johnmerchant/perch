use crate::bus::{is_signal, wait, At, Bus, ITSELF};
use dbus::arg::{PropMap, RefArg, Variant};
use dbus::{Message, Path};
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

const DESKTOP_FILE_ID: &str = "dev.johnmerchant.Perch";

#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub id: String,
    pub name: String,
}

const SHOW_HIDE: &str = "show-hide";
const PAUSE: &str = "pause-notifications";
const CAMERA: &str = "camera-";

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

pub fn tray_command(id: &str) -> Option<(&'static str, &str)> {
    match id {
        SHOW_HIDE => Some(("toggle", "")),
        PAUSE => Some(("pausetoggle", "")),
        _ => id.strip_prefix(CAMERA).map(|camera| ("popup", camera)),
    }
}

#[derive(Debug, PartialEq)]
pub enum Told {
    Service(Service),
    Pressed {
        id: String,
        activation_token: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Service {
    Plasma,
    Portal,
    NoneOnThisDesktop,
}

pub struct Shortcuts {
    wanted: Arc<Mutex<Vec<Action>>>,
    thread_runs_while_open: UnixStream,
    done: mpsc::Receiver<()>,
}

impl Shortcuts {
    pub fn start(
        address: Option<String>,
        sandboxed: bool,
        actions: Vec<Action>,
        tell: impl Fn(Told) + Send + 'static,
    ) -> std::io::Result<Self> {
        let (thread_runs_while_open, woken) = UnixStream::pair()?;
        let wanted = Arc::new(Mutex::new(actions));
        let (finished, done) = mpsc::channel::<()>();
        let shared = Arc::clone(&wanted);
        std::thread::Builder::new()
            .name("shortcuts".into())
            .spawn(move || {
                if let Err(e) = run(address, sandboxed, &shared, &woken, &tell) {
                    log::warn!("global shortcuts: {e}");
                    tell(Told::Service(Service::NoneOnThisDesktop));
                }
                drop(finished);
            })?;
        Ok(Self {
            wanted,
            thread_runs_while_open,
            done,
        })
    }

    pub fn set(&self, actions: Vec<Action>) {
        *crate::sync::lock(&self.wanted) = actions;
        let _ = (&self.thread_runs_while_open).write_all(&[1]);
    }

    pub fn give_keys_back(self) {
        const GOODBYES_WITHIN: Duration = Duration::from_millis(500);
        drop(self.thread_runs_while_open);
        let _ = self.done.recv_timeout(GOODBYES_WITHIN);
    }
}

type Fault = Box<dyn std::error::Error + Send + Sync>;

enum Keys {
    Plasma(Plasma),
    Portal(Portal),
}

fn run(
    address: Option<String>,
    sandboxed: bool,
    wanted: &Mutex<Vec<Action>>,
    woken: &UnixStream,
    tell: &impl Fn(Told),
) -> Result<(), Fault> {
    let bus = match address {
        Some(address) => Bus::at(&address)?,
        None => Bus::session()?,
    };
    let mut keys = if !sandboxed && bus.names()?.iter().any(|n| n == PLASMA) {
        tell(Told::Service(Service::Plasma));
        Keys::Plasma(Plasma::new(&bus)?)
    } else {
        let portal = Portal::new(&bus, sandboxed)?;
        tell(Told::Service(Service::Portal));
        Keys::Portal(portal)
    };
    loop {
        let actions = crate::sync::lock(wanted).clone();
        match &mut keys {
            Keys::Plasma(p) => p.sync(&bus, &actions)?,
            Keys::Portal(p) => p.sync(&bus, &actions)?,
        }
        let without_waiting = Some(Duration::ZERO);
        bus.read_write(without_waiting)
            .map_err(|()| "the session bus went away")?;
        let mut calls_or_bus_brought_signals = false;
        while let Some(message) = bus.pop_message() {
            calls_or_bus_brought_signals = true;
            let pressed = match &mut keys {
                Keys::Plasma(p) => p.hear(&message),
                Keys::Portal(p) => p.hear(&bus, &message)?,
            };
            if let Some(pressed) = pressed {
                tell(pressed);
            }
        }
        if !calls_or_bus_brought_signals && !wait(woken, &[&bus], None) {
            match &mut keys {
                Keys::Plasma(p) => p.release(&bus),
                Keys::Portal(p) => p.close(&bus),
            }
            bus.flush();
            return Ok(());
        }
    }
}

const SERVICE_ANSWERS_WITHIN: Duration = Duration::from_secs(5);

const PLASMA: &str = "org.kde.kglobalaccel";
const PLASMA_ACTIONS: &str = "org.kde.KGlobalAccel";
const PLASMA_COMPONENT: &str = "org.kde.kglobalaccel.Component";
const PLASMA_KEYS: At = At {
    service: PLASMA,
    path: "/kglobalaccel",
    interface: PLASMA_ACTIONS,
};
const OWNER_IS_PRESENT: u32 = 2;
const KEYS_ARE_DEFAULTS: u32 = 8;

type QKeySequence = (Vec<i32>,);

struct Plasma {
    registered: Vec<Action>,
}

fn plasma_id(action: &Action) -> Vec<String> {
    let (component, component_shown) = (DESKTOP_FILE_ID, "Perch");
    [component, &action.id, component_shown, &action.name]
        .map(str::to_owned)
        .to_vec()
}

impl Plasma {
    fn new(bus: &Bus) -> Result<Self, Fault> {
        let component_path = format!("/component/{}", DESKTOP_FILE_ID.replace('.', "_"));
        bus.follow(&format!("type='signal',sender='{PLASMA}',interface='{PLASMA_COMPONENT}',path='{component_path}',member='globalShortcutPressed'"))?;
        let service_restarted = format!("type='signal',sender='{ITSELF}',interface='{ITSELF}',member='NameOwnerChanged',arg0='{PLASMA}'");
        bus.follow(&service_restarted)?;
        Ok(Self {
            registered: Vec::new(),
        })
    }

    fn sync(&mut self, bus: &Bus, wanted: &[Action]) -> Result<(), Fault> {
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
            Self::release_but_keep_assigned(bus, &action);
        }
        for action in wanted.iter().filter(|w| !self.registered.contains(w)) {
            let id = plasma_id(action);
            bus.call(
                PLASMA_KEYS.method("doRegister")?.append1(&id),
                SERVICE_ANSWERS_WITHIN,
            )?;
            let no_suggestion = Vec::<QKeySequence>::new();
            let keys = |flags| {
                Ok::<_, Fault>(PLASMA_KEYS.method("setShortcutKeys")?.append3(
                    &id,
                    &no_suggestion,
                    flags,
                ))
            };
            bus.call(keys(KEYS_ARE_DEFAULTS)?, SERVICE_ANSWERS_WITHIN)?;
            bus.call(keys(OWNER_IS_PRESENT)?, SERVICE_ANSWERS_WITHIN)?;
        }
        self.registered = wanted.to_vec();
        Ok(())
    }

    fn release_but_keep_assigned(bus: &Bus, action: &Action) {
        if let Ok(m) = PLASMA_KEYS.method("setInactive") {
            let mut m = m.append1(plasma_id(action));
            m.set_no_reply(true);
            m.set_auto_start(false);
            let _ = bus.send(m);
        }
    }

    fn release(&mut self, bus: &Bus) {
        for action in self.registered.drain(..) {
            Self::release_but_keep_assigned(bus, &action);
        }
    }

    fn hear(&mut self, message: &Message) -> Option<Told> {
        if is_signal(message, ITSELF, "NameOwnerChanged") {
            if let Ok((name, _, owner)) = message.read3::<String, String, String>() {
                let new_one_knows_no_actions = name == PLASMA && !owner.is_empty();
                if new_one_knows_no_actions {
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
                activation_token: String::new(),
            })
    }
}

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const PORTAL_SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";
const PORTAL_REQUEST: &str = "org.freedesktop.portal.Request";
const PORTAL_KEYS: At = At {
    service: PORTAL,
    path: PORTAL_PATH,
    interface: PORTAL_SHORTCUTS,
};

struct Portal {
    single_use_session: Option<Path<'static>>,
    session_actions: Vec<Action>,
    awaited_request: Option<Path<'static>>,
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
    fn new(bus: &Bus, sandboxed: bool) -> Result<Self, Fault> {
        if !sandboxed {
            let hello = At {
                interface: "org.freedesktop.host.portal.Registry",
                ..PORTAL_KEYS
            }
            .method("Register")?;
            let _older_portals_lack_it = bus.call(
                hello.append2(DESKTOP_FILE_ID, PropMap::new()),
                SERVICE_ANSWERS_WITHIN,
            );
        }
        bus.property::<u32>(PORTAL_KEYS, "version", SERVICE_ANSWERS_WITHIN)
            .map_err(|_| "this desktop has none")?;
        bus.follow(&format!(
            "type='signal',sender='{PORTAL}',interface='{PORTAL_REQUEST}',member='Response'"
        ))?;
        bus.follow(&format!(
            "type='signal',sender='{PORTAL}',interface='{PORTAL_SHORTCUTS}',member='Activated'"
        ))?;
        Ok(Self {
            single_use_session: None,
            session_actions: Vec::new(),
            awaited_request: None,
            serial: 0,
        })
    }

    fn token(&mut self) -> String {
        self.serial += 1;
        format!("perch{}", self.serial)
    }

    fn sync(&mut self, bus: &Bus, wanted: &[Action]) -> Result<(), Fault> {
        let cameras_are_known = wanted.iter().any(|a| a.id.starts_with(CAMERA));
        if self.awaited_request.is_some() || self.session_actions == wanted || !cameras_are_known {
            return Ok(());
        }
        self.close(bus);
        self.session_actions = wanted.to_vec();
        let options = options(&[
            ("handle_token", self.token()),
            ("session_handle_token", self.token()),
        ]);
        let m = PORTAL_KEYS.method("CreateSession")?.append1(options);
        self.awaited_request = bus
            .call(m, SERVICE_ANSWERS_WITHIN)?
            .get1::<Path>()
            .map(Path::into_static);
        Ok(())
    }

    fn close(&mut self, bus: &Bus) {
        if let Some(session) = self.single_use_session.take() {
            let at = At {
                service: PORTAL,
                path: &session,
                interface: "org.freedesktop.portal.Session",
            };
            if let Ok(mut m) = at.method("Close") {
                m.set_no_reply(true);
                let _ = bus.send(m);
            }
        }
    }

    fn hear(&mut self, bus: &Bus, message: &Message) -> Result<Option<Told>, Fault> {
        if is_signal(message, PORTAL_REQUEST, "Response") {
            if self.awaited_request.is_some()
                && message.path().map(Path::into_static) == self.awaited_request
            {
                self.awaited_request = None;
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
        if Some(&session.into_static()) != self.single_use_session.as_ref() {
            return Ok(None);
        }
        let activation_token = options
            .get("activation_token")
            .and_then(|t| t.0.as_str())
            .unwrap_or("")
            .to_owned();
        Ok(self
            .session_actions
            .iter()
            .any(|a| a.id == id)
            .then_some(Told::Pressed {
                id,
                activation_token,
            }))
    }

    fn answered(&mut self, bus: &Bus, message: &Message) -> Result<(), Fault> {
        let (code, results) = message.read2::<u32, PropMap>()?;
        let not_assigned = code != 0;
        if not_assigned {
            log::info!("global shortcuts: not assigned");
            return Ok(());
        }
        if self.single_use_session.is_some() {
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
            .session_actions
            .iter()
            .map(|a| (a.id.clone(), options(&[("description", a.name.clone())])))
            .collect();
        let mut m = PORTAL_KEYS.method("BindShortcuts")?;
        m.append_all((
            session.clone(),
            shortcuts,
            "",
            options(&[("handle_token", self.token())]),
        ));
        self.single_use_session = Some(session);
        self.awaited_request = bus
            .call(m, SERVICE_ANSWERS_WITHIN)?
            .get1::<Path>()
            .map(Path::into_static);
        Ok(())
    }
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
    fn action_ids_never_change_since_the_users_keys_are_kept_by_them() {
        let all = cameras(&["front_door", "bad name"]);
        let ids: Vec<&str> = all.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(
            ids,
            ["show-hide", "pause-notifications", "camera-front_door"]
        );
    }

    #[test]
    fn every_action_is_a_command_the_tray_knows() {
        let all = cameras(&["front_door", "bad name"]);
        assert_eq!(tray_command("show-hide"), Some(("toggle", "")));
        assert_eq!(
            tray_command("pause-notifications"),
            Some(("pausetoggle", ""))
        );
        assert_eq!(
            tray_command("camera-front_door"),
            Some(("popup", "front_door"))
        );
        assert_eq!(tray_command("other"), None);
        for (name, argument) in all.iter().filter_map(|a| tray_command(&a.id)) {
            assert!(crate::instance::COMMANDS.contains(&name));
            assert!(crate::instance::valid_argument(argument));
        }
    }

    struct PrivateSessionBus {
        process: Child,
        address: String,
        _config: tempdir::Dir,
    }

    impl Drop for PrivateSessionBus {
        fn drop(&mut self) {
            let _ = self.process.kill();
            let _ = self.process.wait();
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

    impl PrivateSessionBus {
        fn start_if_installed(name: &str) -> Option<Self> {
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
                process: daemon,
                address: address.trim().to_owned(),
                _config: dir,
            })
        }

        fn serve(
            &self,
            name: &str,
            answer: impl Fn(&Message) -> Vec<Message> + Send + 'static,
        ) -> mpsc::Receiver<String> {
            let bus = Bus::at(&self.address).unwrap();
            bus.take_name(name).unwrap();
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

    fn pressed(id: &str, activation_token: &str) -> Told {
        Told::Pressed {
            id: id.into(),
            activation_token: activation_token.into(),
        }
    }

    #[test]
    fn a_restarted_plasma_service_is_told_the_actions_again() {
        let mut plasma = Plasma {
            registered: cameras(&["front"]),
        };
        let owner_changed = |new_owner: &str| {
            Message::new_signal("/org/freedesktop/DBus", ITSELF, "NameOwnerChanged")
                .unwrap()
                .append3(PLASMA, "", new_owner)
        };
        assert_eq!(plasma.hear(&owner_changed("")), None);
        assert_eq!(plasma.registered, cameras(&["front"]));
        assert_eq!(plasma.hear(&owner_changed(":1.5")), None);
        assert_eq!(plasma.registered, Vec::new());
    }

    #[test]
    fn plasma_gets_no_suggested_keys_and_keys_are_given_back_not_forgotten() {
        let Some(bus) = PrivateSessionBus::start_if_installed("plasma") else {
            return;
        };
        let calls = bus.serve(PLASMA, |m| {
            let reply = m.method_return();
            assert_ne!(&*m.member().unwrap(), "unregister");
            if &*m.member().unwrap() != "setShortcutKeys" {
                return vec![reply];
            }
            let (id, keys, flags) = m.read3::<Vec<String>, Vec<QKeySequence>, u32>().unwrap();
            assert_eq!(keys, Vec::<QKeySequence>::new());
            assert_eq!(id[0], DESKTOP_FILE_ID);
            let mut out = vec![reply.append1(keys)];
            if flags == OWNER_IS_PRESENT && id[1].starts_with(CAMERA) {
                let path = "/component/dev_johnmerchant_Perch";
                let signal = |action: &str| {
                    Message::new_signal(path, PLASMA_COMPONENT, "globalShortcutPressed")
                        .unwrap()
                        .append3(DESKTOP_FILE_ID, action, 5i64)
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
        let another_servers_cameras = cameras(&["yard"]);
        keys.set(another_servers_cameras);
        until(&calls, "setInactive camera-front");
        assert_eq!(told.recv_timeout(SOON), Ok(pressed("camera-yard", "")));
        keys.give_keys_back();
        until(&calls, "setInactive camera-yard");
    }

    #[test]
    fn without_plasma_the_portal_asks_once_the_cameras_are_known() {
        let Some(bus) = PrivateSessionBus::start_if_installed("portal") else {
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
        keys.give_keys_back();
        until(&calls, "Close");
    }

    #[test]
    fn a_desktop_without_either_says_so() {
        let Some(bus) = PrivateSessionBus::start_if_installed("neither") else {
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
        assert_eq!(
            told.recv_timeout(SOON),
            Ok(Told::Service(Service::NoneOnThisDesktop))
        );
        keys.give_keys_back();
    }
}
