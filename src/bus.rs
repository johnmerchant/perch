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

const BUS_DAEMON_TIMEOUT: Duration = Duration::from_secs(5);
pub const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

#[derive(Clone, Copy)]
pub struct At<'a> {
    pub service: &'a str,
    pub path: &'a str,
    pub interface: &'a str,
}

impl At<'_> {
    pub fn method(&self, method: &str) -> Result<Message, Error> {
        let invalid_name_the_crate_panics_on = |e: String| Error::new_failed(&e);
        Ok(Message::method_call(
            &BusName::new(self.service).map_err(invalid_name_the_crate_panics_on)?,
            &Path::new(self.path).map_err(invalid_name_the_crate_panics_on)?,
            &Interface::new(self.interface).map_err(invalid_name_the_crate_panics_on)?,
            &Member::new(method).map_err(invalid_name_the_crate_panics_on)?,
        ))
    }
}

pub const ITSELF: &str = "org.freedesktop.DBus";
const DAEMON: At = At {
    service: ITSELF,
    path: "/org/freedesktop/DBus",
    interface: ITSELF,
};

pub fn is_signal(message: &Message, interface: &str, member: &str) -> bool {
    message.interface().is_some_and(|i| &*i == interface)
        && message.member().is_some_and(|m| &*m == member)
}

pub struct Bus(Channel);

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

    pub fn at(address: &str) -> Result<Self, Error> {
        let mut channel = Channel::open_private(address)?;
        channel.register()?;
        channel.set_watch_enabled(true);
        Ok(Self(channel))
    }

    pub fn call(&self, message: Message, within: Duration) -> Result<Message, Error> {
        self.0.send_with_reply_and_block(message, within)
    }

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

    pub fn take_name(&self, name: &str) -> Result<(), Error> {
        self.call(
            DAEMON.method("RequestName")?.append2(name, 0u32),
            BUS_DAEMON_TIMEOUT,
        )?;
        Ok(())
    }

    pub fn names(&self) -> Result<Vec<String>, Error> {
        Ok(self
            .call(DAEMON.method("ListNames")?, BUS_DAEMON_TIMEOUT)?
            .read1()?)
    }

    pub fn names_it_can_start(&self) -> Result<Vec<String>, Error> {
        Ok(self
            .call(DAEMON.method("ListActivatableNames")?, BUS_DAEMON_TIMEOUT)?
            .read1()?)
    }

    pub fn user_of(&self, name: &str) -> Option<u32> {
        let ask = DAEMON.method("GetConnectionUnixUser").ok()?.append1(name);
        self.call(ask, Duration::from_secs(1)).ok()?.get1()
    }

    pub fn follow(&self, rule: &str) -> Result<(), Error> {
        self.call(DAEMON.method("AddMatch")?.append1(rule), BUS_DAEMON_TIMEOUT)?;
        Ok(())
    }
}

pub fn wait(mut wake: &UnixStream, buses: &[&Bus], at_most: Option<Duration>) -> bool {
    let mut fds = vec![PollFd::new(wake, PollFlags::IN)];
    for bus in buses {
        // SAFETY: the connection's own socket, open as long as the connection, which outlives `fds`.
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
        theirs.set_nonblocking(true).unwrap();
        assert!(wait(&theirs, &[], Some(Duration::ZERO)));
        ours.write_all(&[1]).unwrap();
        assert!(wait(&theirs, &[], None));
        let nothing_left_to_read = (&theirs).read(&mut [0; 1]).is_err();
        assert!(nothing_left_to_read);
        assert!(wait(&theirs, &[], Some(Duration::from_millis(1))));
        let waiting = std::thread::spawn(move || wait(&theirs, &[], None));
        drop(ours);
        assert!(!waiting.join().unwrap());
    }

    #[test]
    fn what_is_left_unread_wakes_the_next_wait() {
        let (mut ours, theirs) = UnixStream::pair().unwrap();
        ours.write_all(&[1; 65]).unwrap();
        assert!(wait(&theirs, &[], None));
        assert!(wait(&theirs, &[], None));
    }

    #[test]
    fn an_invalid_name_is_an_error_not_a_panic() {
        let at = At {
            service: "no spaces please",
            path: "/",
            interface: "a.b",
        };
        assert!(at.method("Get").is_err());
        assert!(DAEMON.method("Get").is_ok());
    }
}
