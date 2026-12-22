//! One running copy per user: the first binds an abstract Unix socket;
//! later ones connect to it, ask the first to show its window, and exit.
//!
//! The same socket serves the Plasma tray applet, which runs in plasmashell
//! and has no session of its own: `perch --tray-status` prints what the tray
//! shows, and `perch --tray <command> [argument]` acts on it. An abstract
//! socket has no file permissions, so every connection from another user
//! is refused.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::sync::Mutex;
use std::time::Duration;

static LISTENER: Mutex<Option<UnixListener>> = Mutex::new(None);

/// What another process asks of the running copy.
#[derive(Debug, PartialEq)]
pub enum Request {
    /// Show the window, with the launcher's activation token (or "").
    Activate(String),
    /// What the tray shows, as JSON; `expanded` while its popup is open.
    Status { expanded: bool },
    /// The cameras alone, for the desktop widget and the wallpaper.
    Cameras,
    /// A tray action: one of [`COMMANDS`], with its argument.
    Command(String, String),
}

/// The tray's actions, and KRunner's. Arguments are camera names, review and
/// tracked object ids, section names or minutes.
pub const COMMANDS: &[&str] = &[
    "open",
    "section",
    "camera",
    "history",
    "event",
    "review",
    "reviewed",
    "pause",
    "resume",
    "popup",
    "toggle",
    "pausetoggle",
];

/// A command this copy was started to do, because no copy ran.
static STARTED_FOR: Mutex<Option<(String, String)>> = Mutex::new(None);

/// Whether to start Perch for a command when no copy runs. (There is
/// nothing to mark reviewed from outside it.)
pub fn starts_perch(command: &str) -> bool {
    command != "reviewed"
}

/// Whether a command does its work without the window.
pub fn in_background(command: &str) -> bool {
    matches!(
        command,
        "reviewed" | "pause" | "resume" | "pausetoggle" | "popup"
    )
}

/// Whether a command waits for the connection to Frigate: it shows
/// something of Frigate's.
pub fn needs_frigate(command: &str) -> bool {
    command == "popup" || !(in_background(command) || matches!(command, "open" | "toggle"))
}

pub fn start_for(command: &str, argument: &str) {
    // Not there is hidden, so this shows it.
    let command = if command == "toggle" { "open" } else { command };
    *crate::sync::lock(&STARTED_FOR) = Some((command.to_owned(), argument.to_owned()));
}

pub fn started_for() -> Option<(String, String)> {
    crate::sync::lock(&STARTED_FOR).clone()
}

fn address() -> std::io::Result<SocketAddr> {
    // PERCH_INSTANCE (a test hook) names a separate copy, so a test can run
    // beside the user's own Perch.
    let instance = std::env::var("PERCH_INSTANCE").unwrap_or_default();
    // A strictly confined snap may only use abstract names under its own.
    let prefix = match std::env::var("SNAP_INSTANCE_NAME") {
        Ok(snap) if !snap.is_empty() => format!("snap.{snap}.perch"),
        _ => "dev.johnmerchant.Perch".to_owned(),
    };
    SocketAddr::from_abstract_name(format!("{prefix}-{}{instance}", uid()))
}

pub fn uid() -> u32 {
    rustix::process::getuid().as_raw()
}

/// The uid of the process at the other end of `conn`.
///
/// Not rustix's `socket_peercred`: its `UCred` holds the pid as a non-zero
/// `Pid`, but the kernel reports pid 0 for a peer outside our pid namespace,
/// which is every peer when Perch runs in a Flatpak sandbox (plasmashell's
/// tray applet, `perch --tray-status`, a second launch). That zero lands in
/// the niche `io::Result` keeps its error in, so the answer read back as an
/// error and every connection was refused. nix keeps the pid as a plain
/// `pid_t`; only the uid matters here.
fn peer_uid(conn: &UnixStream) -> Option<u32> {
    nix::sys::socket::getsockopt(conn, nix::sys::socket::sockopt::PeerCredentials)
        .ok()
        .map(|cred| cred.uid())
}

/// Camera names and review ids: letters, digits and `_.:-`, as Frigate
/// makes them, and short.
pub fn valid_argument(arg: &str) -> bool {
    arg.len() <= 128
        && arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
}

/// Parse one request line.
pub fn parse(line: &str) -> Option<Request> {
    let line = line.trim_end_matches(['\r', '\n']);
    let mut words = line.splitn(3, ' ');
    match words.next()? {
        "activate" => Some(Request::Activate(words.next().unwrap_or("").to_owned())),
        "status" => Some(match words.next() {
            Some("cameras") => Request::Cameras,
            asked => Request::Status {
                expanded: asked == Some("expanded"),
            },
        }),
        "command" => {
            let name = words.next()?;
            let arg = words.next().unwrap_or("");
            (COMMANDS.contains(&name) && valid_argument(arg))
                .then(|| Request::Command(name.to_owned(), arg.to_owned()))
        }
        _ => None,
    }
}

/// What the running copy answers to "activate", so a new copy can tell it
/// from one that is exiting (which answers nothing).
pub const ACTIVATED: &str = "ok";

/// True if this is the only copy; otherwise the running one has been asked
/// to show itself.
pub fn claim() -> bool {
    let Ok(addr) = address() else { return true };
    // Pass on the launcher's activation token, so the running copy may
    // raise its window on Wayland.
    let token = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
    claim_with(
        || match UnixListener::bind_addr(&addr) {
            Ok(l) => {
                *crate::sync::lock(&LISTENER) = Some(l);
                true
            }
            Err(_) => false,
        },
        || ask(&format!("activate {token}")),
        Duration::from_secs(5),
    )
}

/// The rules of `claim`, given a way to take the name and to ask whoever
/// holds it: a copy that says it showed itself wins; one that answers
/// nothing may be exiting (started again right after it was stopped), so
/// keep trying for the name for up to `wait`, asking it only once.
fn claim_with(
    mut bind: impl FnMut() -> bool,
    mut ask: impl FnMut() -> Option<String>,
    wait: Duration,
) -> bool {
    let deadline = std::time::Instant::now() + wait;
    // Some copy took the request but did not say it showed itself: an
    // exiting one, or an older Perch that never answers.
    let mut asked = false;
    loop {
        if bind() {
            return true;
        }
        if !asked {
            match ask() {
                Some(answer) if answer == ACTIVATED => return false,
                Some(_) => asked = true,
                // Nothing listens, yet the name is taken: about to be free.
                None => {}
            }
        }
        if std::time::Instant::now() >= deadline {
            // Still taken: a copy that got the request runs on; with no
            // copy answering at all, run anyway.
            return !asked;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Send `line` to the running copy and return its answer (empty if it has
/// none), or None if no copy runs.
pub fn ask(line: &str) -> Option<String> {
    let mut s = UnixStream::connect_addr(&address().ok()?).ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    s.write_all(format!("{line}\n").as_bytes()).ok()?;
    let _ = s.shutdown(std::net::Shutdown::Write);
    let mut answer = String::new();
    let _ = s.take(1 << 20).read_to_string(&mut answer);
    Some(answer.trim_end().to_owned())
}

/// Answer requests from other processes (on a background thread): `handle`
/// returns the reply, if the request has one.
pub fn listen(handle: impl Fn(Request) -> Option<String> + Send + 'static) {
    let Some(listener) = crate::sync::lock(&LISTENER).take() else {
        return;
    };
    let started = std::thread::Builder::new()
        .name("instance".into())
        .spawn(move || {
            for mut conn in listener.incoming().flatten() {
                if peer_uid(&conn) != Some(uid()) {
                    continue;
                }
                let _ = conn.set_read_timeout(Some(Duration::from_secs(1)));
                let mut line = String::new();
                let _ = BufReader::new((&conn).take(4096)).read_line(&mut line);
                if let Some(reply) = parse(&line).and_then(&handle) {
                    let _ = conn.write_all(format!("{reply}\n").as_bytes());
                }
            }
        });
    if let Err(e) = started {
        log::error!("a second copy of Perch cannot reach this one: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_requests() {
        assert_eq!(
            parse("activate tok\n"),
            Some(Request::Activate("tok".into()))
        );
        assert_eq!(parse("activate \n"), Some(Request::Activate(String::new())));
        assert_eq!(parse("status\n"), Some(Request::Status { expanded: false }));
        assert_eq!(
            parse("status expanded\n"),
            Some(Request::Status { expanded: true })
        );
        assert_eq!(parse("status cameras\n"), Some(Request::Cameras));
        assert_eq!(
            parse("command camera front_door\n"),
            Some(Request::Command("camera".into(), "front_door".into()))
        );
        assert_eq!(
            parse("command review 1797398247.344265-ovyajp"),
            Some(Request::Command(
                "review".into(),
                "1797398247.344265-ovyajp".into()
            ))
        );
        assert_eq!(
            parse("command popup front_door"),
            Some(Request::Command("popup".into(), "front_door".into()))
        );
        assert_eq!(
            parse("command pausetoggle"),
            Some(Request::Command("pausetoggle".into(), String::new()))
        );
        assert_eq!(
            parse("command open"),
            Some(Request::Command("open".into(), String::new()))
        );
    }

    #[test]
    fn a_running_copy_that_answers_keeps_its_place() {
        let mut asks = 0;
        let claimed = claim_with(
            || false,
            || {
                asks += 1;
                Some(ACTIVATED.to_owned())
            },
            Duration::from_secs(5),
        );
        assert!(!claimed);
        assert_eq!(asks, 1);
    }

    #[test]
    fn an_exiting_copy_hands_over() {
        // Started right after the old copy was stopped: the name is taken
        // for a moment, and the old copy no longer answers.
        let mut tries = 0;
        let mut asks = 0;
        let claimed = claim_with(
            || {
                tries += 1;
                tries > 3
            },
            || {
                asks += 1;
                Some(String::new())
            },
            Duration::from_secs(5),
        );
        assert!(claimed);
        assert_eq!(asks, 1, "asked once, not once per try");
    }

    #[test]
    fn an_older_copy_that_never_answers_keeps_its_place() {
        let claimed = claim_with(|| false, || Some(String::new()), Duration::from_millis(300));
        assert!(!claimed);
        // Nobody listening at all, and the name never frees: run anyway.
        assert!(claim_with(|| false, || None, Duration::from_millis(300)));
    }

    #[test]
    fn what_commands_need() {
        for command in ["section", "camera", "review"] {
            assert!(needs_frigate(command) && starts_perch(command) && !in_background(command));
        }
        // From the task manager's menu, with no Perch running.
        for command in ["pause", "resume", "pausetoggle"] {
            assert!(starts_perch(command) && in_background(command) && !needs_frigate(command));
        }
        for command in ["open", "toggle"] {
            assert!(!needs_frigate(command) && !in_background(command));
        }
        // It has a window of its own.
        assert!(needs_frigate("popup") && in_background("popup"));
        assert!(!starts_perch("reviewed"));
    }

    #[test]
    fn refuses_bad_requests() {
        assert_eq!(parse("command rm -rf"), None);
        assert_eq!(parse("command camera ../../etc"), None);
        assert_eq!(parse("command camera a b"), None);
        assert_eq!(parse(&format!("command camera {}", "a".repeat(200))), None);
        assert_eq!(parse("hello"), None);
    }
}
