//! One running copy per user: the first binds an abstract Unix socket;
//! later ones connect to it, ask the first to show its window, and exit.

use std::io::{Read, Write};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::sync::Mutex;

static LISTENER: Mutex<Option<UnixListener>> = Mutex::new(None);

fn address() -> std::io::Result<SocketAddr> {
    // SAFETY: getuid cannot fail.
    let uid = unsafe { libc::getuid() };
    SocketAddr::from_abstract_name(format!("org.perch.Perch-{uid}"))
}

/// True if this is the only copy; otherwise the running one has been asked
/// to show itself.
pub fn claim() -> bool {
    let Ok(addr) = address() else { return true };
    match UnixListener::bind_addr(&addr) {
        Ok(l) => {
            *LISTENER.lock().unwrap() = Some(l);
            true
        }
        Err(_) => {
            if let Ok(mut s) = UnixStream::connect_addr(&addr) {
                // Pass on the launcher's activation token, so the running
                // copy may raise its window on Wayland.
                let token = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
                let _ = s.write_all(format!("activate {token}\n").as_bytes());
                false
            } else {
                true // a stale name; carry on alone
            }
        }
    }
}

/// Call `on_activate` (from a background thread) whenever another copy
/// starts, with its activation token (or an empty string).
pub fn listen(on_activate: impl Fn(String) + Send + 'static) {
    let Some(listener) = LISTENER.lock().unwrap().take() else {
        return;
    };
    std::thread::Builder::new()
        .name("instance".into())
        .spawn(move || {
            for mut conn in listener.incoming().flatten() {
                let mut buf = Vec::new();
                let _ = conn.set_read_timeout(Some(std::time::Duration::from_secs(1)));
                let _ = (&mut conn).take(4096).read_to_end(&mut buf);
                let line = String::from_utf8_lossy(&buf);
                if let Some(rest) = line.strip_prefix("activate") {
                    on_activate(rest.trim().to_owned());
                }
            }
        })
        .expect("spawn the instance listener");
}
