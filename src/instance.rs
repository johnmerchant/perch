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
    /// A tray action: one of [`COMMANDS`], with its argument.
    Command(String, String),
}

/// The tray's actions. Arguments are camera names, review ids, section
/// names or minutes.
pub const COMMANDS: &[&str] = &[
    "open", "section", "camera", "review", "reviewed", "pause", "resume",
];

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

fn uid() -> u32 {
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
        "status" => Some(Request::Status {
            expanded: words.next() == Some("expanded"),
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

/// True if this is the only copy; otherwise the running one has been asked
/// to show itself.
pub fn claim() -> bool {
    let Ok(addr) = address() else { return true };
    if let Ok(l) = UnixListener::bind_addr(&addr) {
        *crate::sync::lock(&LISTENER) = Some(l);
        true
    } else {
        // Pass on the launcher's activation token, so the running copy may
        // raise its window on Wayland. No answer: a stale name; carry on.
        let token = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
        ask(&format!("activate {token}")).is_none()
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
        assert_eq!(
            parse("command camera porch-cam\n"),
            Some(Request::Command("camera".into(), "porch-cam".into()))
        );
        assert_eq!(
            parse("command review 1797398247.344265-ovyajp"),
            Some(Request::Command(
                "review".into(),
                "1797398247.344265-ovyajp".into()
            ))
        );
        assert_eq!(
            parse("command open"),
            Some(Request::Command("open".into(), String::new()))
        );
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
