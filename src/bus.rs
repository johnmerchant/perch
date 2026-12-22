//! D-Bus, for everything in Perch that speaks it: the system's libdbus,
//! which keyring already uses. A `Bus` is a connection of its own that
//! blocks nobody else; those that follow something sleep in `wait` on a
//! thread of their own. `tools/one-bridge.sh` keeps it here.

use dbus::arg::{Arg, Get, Variant};
use dbus::channel::{BusType, Channel};
use dbus::strings::{BusName, Interface, Member, Path};
use dbus::Message;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::io::{ErrorKind, Read};
use std::os::fd::BorrowedFd;
use std::os::unix::net::UnixStream;
use std::time::Duration;

pub use dbus::Error;

/// How long the bus itself has to answer.
const BUS: Duration = Duration::from_secs(5);
/// Properties of any object.
pub const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// An interface of an object.
#[derive(Clone, Copy)]
pub struct At<'a> {
    pub service: &'a str,
    pub path: &'a str,
    pub interface: &'a str,
}

impl At<'_> {
    /// A call of `method`, to add arguments to and send with `Bus::call`.
    pub fn method(&self, method: &str) -> Result<Message, Error> {
        // Checked here: the crate panics on a name that cannot be.
        let bad = |e: String| Error::new_failed(&e);
        Ok(Message::method_call(
            &BusName::new(self.service).map_err(bad)?,
            &Path::new(self.path).map_err(bad)?,
            &Interface::new(self.interface).map_err(bad)?,
            &Member::new(method).map_err(bad)?,
        ))
    }
}

/// The bus's own name, and its interface's.
pub const ITSELF: &str = "org.freedesktop.DBus";
const DAEMON: At = At {
    service: ITSELF,
    path: "/org/freedesktop/DBus",
    interface: ITSELF,
};

/// Whether `message` is the signal `member` of `interface`.
pub fn is_signal(message: &Message, interface: &str, member: &str) -> bool {
    message.interface().is_some_and(|i| &*i == interface)
        && message.member().is_some_and(|m| &*m == member)
}

pub struct Bus(Channel);

/// To send, and to take in what arrives.
impl std::ops::Deref for Bus {
    type Target = Channel;
    fn deref(&self) -> &Channel {
        &self.0
    }
}

impl Bus {
    pub fn session() -> Result<Self, Error> {
        Self::open(BusType::Session)
    }

    pub fn open(which: BusType) -> Result<Self, Error> {
        let mut channel = Channel::get_private(which)?;
        channel.set_watch_enabled(true);
        Ok(Self(channel))
    }

    /// The bus at `address`.
    pub fn at(address: &str) -> Result<Self, Error> {
        let mut channel = Channel::open_private(address)?;
        channel.register()?;
        channel.set_watch_enabled(true);
        Ok(Self(channel))
    }

    /// Send `message` and wait `within` for the answer.
    pub fn call(&self, message: Message, within: Duration) -> Result<Message, Error> {
        self.0.send_with_reply_and_block(message, within)
    }

    /// A property's value now.
    pub fn property<T>(&self, of: At, name: &str, within: Duration) -> Result<T, Error>
    where
        T: Arg + for<'b> Get<'b>,
    {
        let get = At {
            interface: PROPERTIES,
            ..of
        }
        .method("Get")?
        .append2(of.interface, name);
        let Variant(value) = self.call(get, within)?.read1::<Variant<T>>()?;
        Ok(value)
    }

    /// Be `name` until the connection closes, or wait in line for it while
    /// somebody else is.
    pub fn take_name(&self, name: &str) -> Result<(), Error> {
        self.call(DAEMON.method("RequestName")?.append2(name, 0u32), BUS)?;
        Ok(())
    }

    /// Every name on the bus.
    pub fn names(&self) -> Result<Vec<String>, Error> {
        Ok(self.call(DAEMON.method("ListNames")?, BUS)?.read1()?)
    }

    /// The user whose program has the connection `name`.
    pub fn user_of(&self, name: &str) -> Option<u32> {
        let ask = DAEMON.method("GetConnectionUnixUser").ok()?.append1(name);
        self.call(ask, Duration::from_secs(1)).ok()?.get1()
    }

    /// Hear the signals that match `rule`.
    pub fn follow(&self, rule: &str) -> Result<(), Error> {
        self.call(DAEMON.method("AddMatch")?.append1(rule), BUS)?;
        Ok(())
    }
}

/// Sleep until one of `buses` has something to say, `wake` is written to or
/// `at_most` has gone by; false once the other end of `wake` is closed, which
/// is how a thread is told to stop. Take in what had arrived before this
/// (`pop_message`), and after it call `read_write`.
pub fn wait(mut wake: &UnixStream, buses: &[&Bus], at_most: Option<Duration>) -> bool {
    let mut fds = vec![PollFd::new(wake, PollFlags::IN)];
    for bus in buses {
        // SAFETY: the connection's own socket, which stays open as long as
        // the connection, borrowed for longer than `fds`. libdbus gives only
        // its number.
        #[allow(unsafe_code)]
        let fd = unsafe { BorrowedFd::borrow_raw(bus.watch().fd) };
        fds.push(PollFd::from_borrowed_fd(fd, PollFlags::IN));
    }
    let at_most = at_most.and_then(|t| Timespec::try_from(t).ok());
    loop {
        match poll(&mut fds, at_most.as_ref()) {
            Ok(_) => break,
            Err(rustix::io::Errno::INTR) => {}
            Err(e) => {
                log::warn!("waiting for D-Bus failed: {e}");
                return false;
            }
        }
    }
    if fds.first().is_none_or(|f| f.revents().is_empty()) {
        return true;
    }
    // What is left unread wakes the next wait.
    match wake.read(&mut [0; 64]) {
        Ok(n) => n > 0,
        Err(e) => matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_wait_ends_by_time_by_waking_and_when_told_to_stop() {
        let (mut ours, theirs) = UnixStream::pair().unwrap();
        assert!(wait(&theirs, &[], Some(Duration::ZERO)));
        ours.write_all(&[1]).unwrap();
        assert!(wait(&theirs, &[], None));
        // The byte was taken: only time ends the next.
        assert!(wait(&theirs, &[], Some(Duration::from_millis(1))));
        let waiting = std::thread::spawn(move || wait(&theirs, &[], None));
        drop(ours);
        assert!(!waiting.join().unwrap());
    }

    #[test]
    fn a_call_that_cannot_be_is_an_error() {
        let at = At {
            service: "no spaces please",
            path: "/",
            interface: "a.b",
        };
        assert!(at.method("Get").is_err());
        assert!(DAEMON.method("Get").is_ok());
    }
}
