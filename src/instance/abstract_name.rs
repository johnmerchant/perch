use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};

fn address() -> std::io::Result<SocketAddr> {
    let test_copy = std::env::var("PERCH_INSTANCE").unwrap_or_default();
    let prefix_a_snap_may_use = match std::env::var("SNAP_INSTANCE_NAME") {
        Ok(snap) if !snap.is_empty() => format!("snap.{snap}.perch"),
        _ => "dev.johnmerchant.Perch".to_owned(),
    };
    SocketAddr::from_abstract_name(format!(
        "{prefix_a_snap_may_use}-{}{test_copy}",
        super::uid()
    ))
}

pub fn bind() -> std::io::Result<Option<UnixListener>> {
    Ok(UnixListener::bind_addr(&address()?).ok())
}

pub fn connect() -> std::io::Result<UnixStream> {
    UnixStream::connect_addr(&address()?)
}
