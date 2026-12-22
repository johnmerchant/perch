//! Frigate's event WebSocket (`/ws`): camera state, activity, review
//! segments and stats, pushed as `{"topic": ..., "payload": ...}`. One
//! background thread per session keeps it open, reconnecting with backoff,
//! and hands each message to a callback; it ends when the session is no
//! longer current.
//!
//! Messages to Frigate leave at once, and a camera told to move is always
//! told to stop: when the connection comes back after dropping, when the
//! session ends, and when Perch quits (`settle`).

use crate::session::{self, Session};
use crate::sync::lock;
use nix::poll::{poll, PollFd, PollFlags, PollTimeout};
use nix::sys::eventfd::{EfdFlags, EventFd};
use std::collections::BTreeSet;
use std::os::fd::AsFd;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub enum Event {
    Connected(bool),
    Message { topic: String, payload: String },
}

/// A message for Frigate, e.g. a camera toggle, and when it was given.
struct Outgoing {
    topic: String,
    payload: String,
    at: Instant,
}

/// What the sending side and the socket's thread share.
struct Shared {
    /// Wakes the thread from waiting on the socket; none if the system has
    /// no more descriptors, when messages wait for its next look instead.
    wake: Option<EventFd>,
    /// Messages given and not dealt with yet.
    pending: AtomicUsize,
    /// The PTZ topics last told to move or zoom, and not to stop since.
    moving: Mutex<BTreeSet<String>>,
}

/// Where messages for Frigate go.
#[derive(Clone)]
struct Outbox {
    tx: mpsc::Sender<Outgoing>,
    shared: Arc<Shared>,
}

/// The other end.
struct Inbox {
    rx: mpsc::Receiver<Outgoing>,
    shared: Arc<Shared>,
}

/// The current session's, if connected.
static OUTBOX: Mutex<Option<Outbox>> = Mutex::new(None);

/// A move asked for this long ago, while there was no connection, is not
/// what anyone is asking for now.
const STALE_MOVE: Duration = Duration::from_secs(1);

fn channel() -> (Outbox, Inbox) {
    let (tx, rx) = mpsc::channel();
    let shared = Arc::new(Shared {
        wake: EventFd::from_flags(EfdFlags::EFD_CLOEXEC | EfdFlags::EFD_NONBLOCK).ok(),
        pending: AtomicUsize::new(0),
        moving: Mutex::default(),
    });
    let outbox = Outbox {
        tx,
        shared: Arc::clone(&shared),
    };
    (outbox, Inbox { rx, shared })
}

impl Outbox {
    fn send(&self, topic: &str, payload: &str) {
        self.shared.pending.fetch_add(1, Ordering::SeqCst);
        let message = Outgoing {
            topic: topic.to_owned(),
            payload: payload.to_owned(),
            at: Instant::now(),
        };
        if self.tx.send(message).is_err() {
            self.shared.pending.fetch_sub(1, Ordering::SeqCst);
        }
        self.wake();
    }

    fn wake(&self) {
        if let Some(wake) = &self.shared.wake {
            let _ = wake.write(1);
        }
    }

    /// Nothing waits to be sent, and nothing was left moving.
    fn settled(&self) -> bool {
        self.shared.pending.load(Ordering::SeqCst) == 0 && lock(&self.shared.moving).is_empty()
    }
}

/// Send a message to Frigate, from any thread; dropped when not connected.
pub fn publish(topic: &str, payload: &str) {
    if let Some(outbox) = &*lock(&OUTBOX) {
        outbox.send(topic, payload);
    }
}

/// The session is over: its thread sends what is left and ends.
pub fn close() {
    if let Some(outbox) = lock(&OUTBOX).take() {
        outbox.wake();
    }
}

/// Before Perch exits: stop any camera still moving, and wait (a second at
/// most) for that to be sent.
pub fn settle() {
    let Some(outbox) = lock(&OUTBOX).clone() else {
        return;
    };
    for topic in lock(&outbox.shared.moving).clone() {
        outbox.send(&topic, "STOP");
    }
    let until = Instant::now() + Duration::from_secs(1);
    while !outbox.settled() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Whether a message starts a PTZ camera moving until it is told to stop.
fn starts_moving(topic: &str, payload: &str) -> bool {
    topic.ends_with("/ptz") && (payload.starts_with("MOVE_") || payload.starts_with("ZOOM_"))
}

pub fn spawn(session: Arc<Session>, on_event: impl Fn(Event) + Send + 'static) {
    let (outbox, inbox) = channel();
    if let Err(e) = std::thread::Builder::new()
        .name("frigate-ws".into())
        .spawn(move || run(session, &inbox, on_event))
    {
        log::error!("no live updates: could not start their thread: {e}");
    }
    if let Some(old) = lock(&OUTBOX).replace(outbox) {
        old.wake();
    }
}

fn still_current(session: &Arc<Session>) -> bool {
    session::current().is_some_and(|c| Arc::ptr_eq(&c, session))
}

/// How the socket is kept alive and judged dead.
#[derive(Clone, Copy)]
struct Timing {
    /// Wait for the server at most this long before looking whether the
    /// session changed. (Outgoing messages end the wait at once.)
    poll: Duration,
    /// Ping the server this often. Frigate sends nothing on a quiet
    /// system between its stats (once a minute by default), and a proxy in
    /// front of it may close a connection that idles; the server's pongs
    /// keep it busy and prove it is there.
    ping_every: Duration,
    /// Nothing at all heard for this long (not even a pong): the
    /// connection is dead.
    dead_after: Duration,
}

const TIMING: Timing = Timing {
    poll: Duration::from_millis(500),
    ping_every: Duration::from_secs(15),
    dead_after: Duration::from_secs(45),
};

/// The first retry after a dropped connection comes at once; later ones
/// back off to this.
const MAX_BACKOFF: Duration = Duration::from_secs(15);
/// A connection that lasted this long was healthy: the next drop starts
/// the backoff again.
const HEALTHY: Duration = Duration::from_secs(30);

/// Why a connection ended.
#[derive(Debug, PartialEq)]
enum Ended {
    /// The session is no longer current: stop.
    Replaced,
    /// The server closed it, or it broke, or went silent.
    Dropped(String),
}

type Socket = tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>;

/// The TCP connection under a socket, to wait on.
fn tcp_of(ws: &Socket) -> Option<std::net::TcpStream> {
    use tungstenite::stream::MaybeTlsStream;
    match ws.get_ref() {
        MaybeTlsStream::NativeTls(s) => s.get_ref(),
        MaybeTlsStream::Plain(s) => s,
        _ => return None,
    }
    .try_clone()
    .ok()
}

/// Reads return at once when there is nothing to read: `pump` does its
/// waiting in `wait`. (A timeout, not a non-blocking socket: writes wait.)
fn read_at_once(tcp: &std::net::TcpStream) {
    let _ = tcp.set_read_timeout(Some(Duration::from_millis(1)));
}

/// Wait until the server sends something, a message is waiting to go out,
/// or `most` passes.
fn wait(tcp: &std::net::TcpStream, inbox: &Inbox, most: Duration) {
    let most = PollTimeout::try_from(most).unwrap_or(PollTimeout::ZERO);
    let server = PollFd::new(tcp.as_fd(), PollFlags::POLLIN);
    let polled = if let Some(wake) = &inbox.shared.wake {
        let mut fds = [server, PollFd::new(wake.as_fd(), PollFlags::POLLIN)];
        let polled = poll(&mut fds, most);
        let _ = wake.read();
        polled
    } else {
        poll(&mut [server], most)
    };
    if polled.is_err_and(|e| e != nix::errno::Errno::EINTR) {
        std::thread::sleep(Duration::from_millis(100)); // rather than spin
    }
}

type Sent = Result<(), Box<tungstenite::Error>>;

/// Send one message, keeping track of the cameras it leaves moving.
fn send<S: std::io::Read + std::io::Write>(
    ws: &mut tungstenite::WebSocket<S>,
    shared: &Shared,
    topic: &str,
    payload: &str,
) -> Sent {
    // Before sending: if that fails, it may still have arrived.
    if starts_moving(topic, payload) {
        lock(&shared.moving).insert(topic.to_owned());
    }
    ws.send(tungstenite::Message::text(envelope(topic, payload)))?;
    if payload == "STOP" {
        lock(&shared.moving).remove(topic);
    }
    Ok(())
}

/// Send what waits in the outbox.
fn send_waiting<S: std::io::Read + std::io::Write>(
    ws: &mut tungstenite::WebSocket<S>,
    inbox: &Inbox,
) -> Sent {
    while let Ok(m) = inbox.rx.try_recv() {
        let stale = starts_moving(&m.topic, &m.payload) && m.at.elapsed() > STALE_MOVE;
        let sent = if stale {
            Ok(())
        } else {
            send(ws, &inbox.shared, &m.topic, &m.payload)
        };
        inbox.shared.pending.fetch_sub(1, Ordering::SeqCst);
        sent?;
    }
    Ok(())
}

/// Stop every camera last told to move.
fn stop_moving<S: std::io::Read + std::io::Write>(
    ws: &mut tungstenite::WebSocket<S>,
    shared: &Shared,
) -> Sent {
    let moving = lock(&shared.moving).clone();
    for topic in moving {
        send(ws, shared, &topic, "STOP")?;
    }
    Ok(())
}

/// Read messages from an open socket until it ends, sending the outbox's
/// messages and keeping it alive with pings meanwhile.
fn pump<S: std::io::Read + std::io::Write>(
    ws: &mut tungstenite::WebSocket<S>,
    tcp: &std::net::TcpStream,
    inbox: &Inbox,
    on_event: &impl Fn(Event),
    timing: Timing,
    current: &impl Fn() -> bool,
) -> Ended {
    let mut heard = Instant::now();
    let mut pinged = Instant::now();
    // The last connection dropped with a camera moving, or its stop was
    // lost with it.
    if let Err(e) = stop_moving(ws, &inbox.shared) {
        return Ended::Dropped(format!("sending: {e}"));
    }
    loop {
        let replaced = !current();
        if let Err(e) = send_waiting(ws, inbox) {
            return Ended::Dropped(format!("sending: {e}"));
        }
        if replaced {
            let _ = stop_moving(ws, &inbox.shared);
            let _ = ws.close(None);
            let _ = ws.flush();
            return Ended::Replaced;
        }
        if pinged.elapsed() >= timing.ping_every {
            pinged = Instant::now();
            if let Err(e) = ws.send(tungstenite::Message::Ping(Vec::new().into())) {
                return Ended::Dropped(format!("ping: {e}"));
            }
        }
        match ws.read() {
            Ok(tungstenite::Message::Text(text)) => {
                heard = Instant::now();
                if let Some((topic, payload)) = parse(&text) {
                    on_event(Event::Message { topic, payload });
                }
            }
            Ok(tungstenite::Message::Close(frame)) => {
                return Ended::Dropped(match frame {
                    Some(f) => format!("closed by the server ({})", f.code),
                    None => "closed by the server".to_owned(),
                });
            }
            Ok(_) => heard = Instant::now(),
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if heard.elapsed() > timing.dead_after {
                    return Ended::Dropped(format!(
                        "nothing heard for {} seconds",
                        timing.dead_after.as_secs()
                    ));
                }
                wait(tcp, inbox, timing.poll);
            }
            Err(e) => return Ended::Dropped(e.to_string()),
        }
    }
}

fn run(session: Arc<Session>, inbox: &Inbox, on_event: impl Fn(Event)) {
    let current = || still_current(&session);
    // Whether QML was last told the socket is up: a drop that reconnects
    // at once is not reported, so "Lost the connection" is not shown for it.
    let mut reported_up = false;
    let mut backoff = Duration::ZERO;
    // Log the first failure of a run of them, not every retry.
    let mut quiet = false;
    while current() {
        match session.websocket("/ws") {
            Ok(mut ws) => {
                let opened = Instant::now();
                if !reported_up {
                    on_event(Event::Connected(true));
                    reported_up = true;
                }
                if quiet {
                    log::info!("event socket: connected again");
                }
                let hello = envelope("onConnect", "");
                let ended = match (ws.send(tungstenite::Message::text(hello)), tcp_of(&ws)) {
                    (Ok(()), Some(tcp)) => {
                        read_at_once(&tcp);
                        pump(&mut ws, &tcp, inbox, &on_event, TIMING, &current)
                    }
                    (Ok(()), None) => Ended::Dropped("no connection to wait on".to_owned()),
                    (Err(e), _) => Ended::Dropped(e.to_string()),
                };
                match ended {
                    Ended::Replaced => return,
                    Ended::Dropped(why) => {
                        log::warn!("event socket: {why}; reconnecting");
                        quiet = true;
                    }
                }
                backoff = if opened.elapsed() >= HEALTHY {
                    Duration::ZERO
                } else {
                    next_backoff(backoff)
                };
            }
            Err(e) => {
                if reported_up {
                    on_event(Event::Connected(false));
                    reported_up = false;
                }
                if quiet {
                    log::debug!("event socket: {e}");
                } else {
                    log::warn!("event socket: could not connect: {e}");
                    quiet = true;
                }
                backoff = next_backoff(backoff);
            }
        }
        std::thread::sleep(backoff);
    }
}

/// The wait before the next attempt: a moment for the first retry, then
/// doubling up to `MAX_BACKOFF`.
fn next_backoff(last: Duration) -> Duration {
    if last.is_zero() {
        Duration::from_millis(250)
    } else {
        (last * 2).min(MAX_BACKOFF)
    }
}

fn envelope(topic: &str, payload: &str) -> String {
    serde_json::json!({ "topic": topic, "payload": payload }).to_string()
}

/// Split a message into its topic and payload; a payload that is not a
/// string (it usually is: JSON within JSON) is passed on as JSON text.
pub(crate) fn parse(text: &str) -> Option<(String, String)> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let topic = v.get("topic")?.as_str()?.to_owned();
    let payload = match v.get("payload") {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    };
    Some((topic, payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_envelopes() {
        let (t, p) = parse(r#"{"topic":"reviews","payload":"{\"type\":\"new\"}"}"#).unwrap();
        assert_eq!(t, "reviews");
        assert_eq!(p, r#"{"type":"new"}"#);
        let (_, p) = parse(r#"{"topic":"front/all","payload":3}"#).unwrap();
        assert_eq!(p, "3");
        assert!(parse("not json").is_none());
    }

    const QUICK: Timing = Timing {
        poll: Duration::from_millis(20),
        ping_every: Duration::from_millis(100),
        dead_after: Duration::from_millis(400),
    };

    /// A WebSocket server on a free port that sends nothing of its own:
    /// `answer` says whether it reads (and so answers pings) or not.
    fn quiet_server(answer: bool) -> (std::net::SocketAddr, std::thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (tcp, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(tcp).unwrap();
            let until = Instant::now() + Duration::from_millis(1500);
            while Instant::now() < until {
                if answer {
                    if ws.read().is_err() {
                        return;
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        });
        (addr, handle)
    }

    fn client(addr: std::net::SocketAddr) -> tungstenite::WebSocket<std::net::TcpStream> {
        let tcp = std::net::TcpStream::connect(addr).unwrap();
        let ws = tungstenite::client(format!("ws://{addr}/ws"), tcp)
            .unwrap()
            .0;
        // Not before: a busy machine may take longer over the handshake.
        read_at_once(ws.get_ref());
        ws
    }

    #[test]
    fn a_quiet_server_that_answers_pings_stays_connected() {
        let (addr, server) = quiet_server(true);
        let mut ws = client(addr);
        let tcp = ws.get_ref().try_clone().unwrap();
        let (_outbox, inbox) = channel();
        let start = Instant::now();
        // Twice as long as silence is allowed: the pongs keep it alive.
        let current = || start.elapsed() < QUICK.dead_after * 2;
        assert_eq!(
            pump(&mut ws, &tcp, &inbox, &|_| {}, QUICK, &current),
            Ended::Replaced
        );
        server.join().unwrap();
    }

    #[test]
    fn a_server_that_stops_answering_is_dropped() {
        let (addr, server) = quiet_server(false);
        let mut ws = client(addr);
        let tcp = ws.get_ref().try_clone().unwrap();
        let (_outbox, inbox) = channel();
        let start = Instant::now();
        let current = || start.elapsed() < Duration::from_secs(5);
        let ended = pump(&mut ws, &tcp, &inbox, &|_| {}, QUICK, &current);
        assert!(matches!(ended, Ended::Dropped(ref why) if why.contains("nothing heard")));
        assert!(start.elapsed() < Duration::from_secs(2));
        drop(ws);
        server.join().unwrap();
    }

    #[test]
    fn backs_off_from_at_once_to_the_limit() {
        let mut b = Duration::ZERO;
        let mut waits = Vec::new();
        for _ in 0..10 {
            b = next_backoff(b);
            waits.push(b);
        }
        assert_eq!(waits[0], Duration::from_millis(250));
        assert!(waits.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(*waits.last().unwrap(), MAX_BACKOFF);
    }

    /// A server that takes `connections` one after another, hanging up on
    /// each (without a goodbye) after `each` messages, or when the client
    /// closes; hands on the PTZ commands it heard and when.
    fn listening_server(
        connections: usize,
        each: usize,
    ) -> (
        std::net::SocketAddr,
        mpsc::Receiver<(Instant, String)>,
        std::thread::JoinHandle<()>,
    ) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            for _ in 0..connections {
                let (tcp, _) = listener.accept().unwrap();
                let mut ws = tungstenite::accept(tcp).unwrap();
                for _ in 0..each {
                    match ws.read() {
                        Ok(tungstenite::Message::Text(t)) => {
                            let (_, payload) = parse(&t).unwrap();
                            tx.send((Instant::now(), payload)).unwrap();
                        }
                        Ok(_) => {}
                        Err(_) => break,
                    }
                }
            }
        });
        (addr, rx, handle)
    }

    const SLOW: Timing = Timing {
        poll: Duration::from_secs(2),
        ping_every: Duration::from_secs(60),
        dead_after: Duration::from_secs(60),
    };

    #[test]
    fn messages_leave_at_once_and_a_session_that_ends_stops_its_cameras() {
        let (addr, heard, server) = listening_server(1, 10);
        let mut ws = client(addr);
        let tcp = ws.get_ref().try_clone().unwrap();
        let (outbox, inbox) = channel();
        let ended = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let done = Arc::clone(&ended);
        let pumping = std::thread::spawn(move || {
            let current = || !done.load(Ordering::SeqCst);
            pump(&mut ws, &tcp, &inbox, &|_| {}, SLOW, &current)
        });
        // Let it settle into its (two second) wait.
        std::thread::sleep(Duration::from_millis(200));
        let given = Instant::now();
        outbox.send("drive/ptz", "MOVE_LEFT");
        let (at, what) = heard.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(what, "MOVE_LEFT");
        assert!(at - given < Duration::from_millis(500));
        assert!(!outbox.settled(), "it is moving");
        ended.store(true, Ordering::SeqCst);
        outbox.wake();
        let (_, what) = heard.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(what, "STOP");
        assert_eq!(pumping.join().unwrap(), Ended::Replaced);
        assert!(outbox.settled());
        server.join().unwrap();
    }

    #[test]
    fn a_camera_left_moving_by_a_drop_is_stopped_on_the_next_connection() {
        let (addr, heard, server) = listening_server(2, 1);
        let (outbox, inbox) = channel();
        let mut ws = client(addr);
        let tcp = ws.get_ref().try_clone().unwrap();
        outbox.send("drive/ptz", "ZOOM_IN");
        let ended = pump(&mut ws, &tcp, &inbox, &|_| {}, QUICK, &|| true);
        assert!(matches!(ended, Ended::Dropped(_)));
        // Moves asked for while there is no connection go nowhere.
        outbox.send("drive/ptz", "MOVE_UP");
        std::thread::sleep(STALE_MOVE + Duration::from_millis(50));
        let mut ws = client(addr);
        let tcp = ws.get_ref().try_clone().unwrap();
        let _ = pump(&mut ws, &tcp, &inbox, &|_| {}, QUICK, &|| true);
        assert!(outbox.settled());
        drop(outbox);
        server.join().unwrap();
        let heard: Vec<String> = heard.iter().map(|(_, p)| p).collect();
        assert_eq!(heard, ["ZOOM_IN", "STOP"]);
    }

    #[test]
    fn only_moves_and_zooms_need_a_stop() {
        assert!(starts_moving("drive/ptz", "MOVE_LEFT"));
        assert!(starts_moving("drive/ptz", "ZOOM_OUT"));
        assert!(!starts_moving("drive/ptz", "preset_gate"));
        assert!(!starts_moving("drive/ptz", "STOP"));
        assert!(!starts_moving("drive/detect/set", "ON"));
    }
}
