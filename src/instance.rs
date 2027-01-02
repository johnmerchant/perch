use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Mutex;
use std::time::Duration;

#[cfg(not(target_os = "freebsd"))]
mod abstract_name;
#[cfg(any(test, target_os = "freebsd"))]
mod socket_file;

#[cfg(not(target_os = "freebsd"))]
use abstract_name as rendezvous;
#[cfg(target_os = "freebsd")]
use socket_file as rendezvous;

static LISTENER: Mutex<Option<UnixListener>> = Mutex::new(None);

#[derive(Debug, PartialEq)]
pub enum Request {
    Activate(String),
    Status { expanded: bool },
    Cameras,
    Command(String, String),
}

pub const COMMANDS: &[&str] = &[
    "open",
    "section",
    "camera",
    "history",
    "event",
    "review",
    "reviewed",
    "dismiss",
    "pause",
    "resume",
    "popup",
    "toggle",
    "pausetoggle",
];

static STARTED_FOR: Mutex<Option<(String, String)>> = Mutex::new(None);

pub fn starts_perch(command: &str) -> bool {
    !matches!(command, "reviewed" | "dismiss")
}

pub fn in_background(command: &str) -> bool {
    matches!(
        command,
        "reviewed" | "dismiss" | "pause" | "resume" | "pausetoggle" | "popup"
    )
}

pub fn needs_frigate(command: &str) -> bool {
    command == "popup" || !(in_background(command) || matches!(command, "open" | "toggle"))
}

pub fn start_for(command: &str, argument: &str) {
    let command = if command == "toggle" { "open" } else { command };
    *crate::sync::lock(&STARTED_FOR) = Some((command.to_owned(), argument.to_owned()));
}

pub fn started_for() -> Option<(String, String)> {
    crate::sync::lock(&STARTED_FOR).clone()
}

pub fn uid() -> u32 {
    rustix::process::getuid().as_raw()
}

#[cfg(not(target_os = "freebsd"))]
fn peer_uid_even_outside_our_pid_namespace(conn: &UnixStream) -> Option<u32> {
    nix::sys::socket::getsockopt(conn, nix::sys::socket::sockopt::PeerCredentials)
        .ok()
        .map(|cred| cred.uid())
}

#[cfg(target_os = "freebsd")]
fn peer_uid_even_outside_our_pid_namespace(conn: &UnixStream) -> Option<u32> {
    nix::sys::socket::getsockopt(conn, nix::sys::socket::sockopt::LocalPeerCred)
        .ok()
        .map(|cred| cred.uid())
}

pub fn valid_argument(arg: &str) -> bool {
    arg.len() <= 128
        && arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
}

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

pub const ACTIVATED: &str = "ok";

pub fn claim() -> bool {
    let activation_token = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
    claim_with(
        || match rendezvous::bind() {
            Ok(Some(l)) => {
                *crate::sync::lock(&LISTENER) = Some(l);
                true
            }
            Ok(None) => false,
            Err(e) => {
                log::warn!("cannot tell whether Perch is already running: {e}");
                true
            }
        },
        || ask(&format!("activate {activation_token}")),
        Duration::from_secs(5),
    )
}

fn claim_with(
    mut bind: impl FnMut() -> bool,
    mut ask: impl FnMut() -> Option<String>,
    wait: Duration,
) -> bool {
    let deadline = std::time::Instant::now() + wait;
    let mut request_went_unanswered = false;
    loop {
        if bind() {
            return true;
        }
        if !request_went_unanswered {
            match ask() {
                Some(answer) if answer == ACTIVATED => return false,
                Some(_) => request_went_unanswered = true,
                None => {}
            }
        }
        if std::time::Instant::now() >= deadline {
            let another_copy_runs_on = request_went_unanswered;
            return !another_copy_runs_on;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn ask(line: &str) -> Option<String> {
    let mut s = rendezvous::connect().ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    s.write_all(format!("{line}\n").as_bytes()).ok()?;
    let _ = s.shutdown(std::net::Shutdown::Write);
    let mut answer = String::new();
    let _ = s.take(1 << 20).read_to_string(&mut answer);
    Some(answer.trim_end().to_owned())
}

pub fn listen(handle: impl Fn(Request) -> Option<String> + Send + 'static) {
    let Some(listener) = crate::sync::lock(&LISTENER).take() else {
        return;
    };
    let started = std::thread::Builder::new()
        .name("instance".into())
        .spawn(move || {
            for mut conn in listener.incoming().flatten() {
                if peer_uid_even_outside_our_pid_namespace(&conn) != Some(uid()) {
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
    fn an_exiting_copy_that_answers_nothing_hands_over() {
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
    }

    #[test]
    fn a_name_that_never_frees_with_nobody_listening_is_no_obstacle() {
        assert!(claim_with(|| false, || None, Duration::from_millis(300)));
    }

    #[test]
    fn commands_that_show_something_of_frigates_wait_for_it() {
        for command in ["section", "camera", "review"] {
            assert!(needs_frigate(command) && starts_perch(command) && !in_background(command));
        }
    }

    #[test]
    fn pausing_from_the_task_managers_menu_starts_perch() {
        for command in ["pause", "resume", "pausetoggle"] {
            assert!(starts_perch(command) && in_background(command) && !needs_frigate(command));
        }
    }

    #[test]
    fn showing_the_window_does_not_wait_for_frigate() {
        for command in ["open", "toggle"] {
            assert!(!needs_frigate(command) && !in_background(command));
        }
    }

    #[test]
    fn a_popup_has_a_window_of_its_own() {
        assert!(needs_frigate("popup") && in_background("popup"));
    }

    #[test]
    fn nothing_can_be_marked_reviewed_with_no_perch_running() {
        assert!(!starts_perch("reviewed"));
        assert!(!starts_perch("dismiss"));
    }

    #[test]
    fn toggling_a_perch_that_is_not_running_shows_it() {
        start_for("toggle", "");
        assert_eq!(started_for(), Some(("open".to_owned(), String::new())));
    }

    #[test]
    fn a_connection_from_this_user_is_recognised() {
        let folder = tempfile::tempdir().unwrap();
        let listener = UnixListener::bind(folder.path().join("sock")).unwrap();
        let _caller = UnixStream::connect(folder.path().join("sock")).unwrap();
        let (accepted, _) = listener.accept().unwrap();
        assert_eq!(
            peer_uid_even_outside_our_pid_namespace(&accepted),
            Some(uid())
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
