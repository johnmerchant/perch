//! Frigate's event WebSocket (`/ws`): camera state, activity, review
//! segments and stats, pushed as `{"topic": ..., "payload": ...}`. One
//! background thread per session keeps it open, reconnecting with backoff,
//! and hands each message to a callback; it ends when the session is no
//! longer current.

use crate::session::{self, Session};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub enum Event {
    Connected(bool),
    Message { topic: String, payload: String },
}

/// Messages to send to Frigate, e.g. a camera toggle.
pub type Outbox = mpsc::Sender<(String, String)>;

pub fn spawn(session: Arc<Session>, on_event: impl Fn(Event) + Send + 'static) -> Outbox {
    let (tx, rx) = mpsc::channel::<(String, String)>();
    if let Err(e) = std::thread::Builder::new()
        .name("frigate-ws".into())
        .spawn(move || run(session, rx, on_event))
    {
        log::error!("no live updates: could not start their thread: {e}");
    }
    tx
}

fn still_current(session: &Arc<Session>) -> bool {
    session::current().is_some_and(|c| Arc::ptr_eq(&c, session))
}

/// How the socket is kept alive and judged dead.
#[derive(Clone, Copy)]
struct Timing {
    /// Each read waits at most this long, so outgoing messages and a
    /// session change are noticed promptly.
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

fn set_poll(ws: &mut Socket, poll: Duration) {
    use tungstenite::stream::MaybeTlsStream;
    let tcp = match ws.get_mut() {
        MaybeTlsStream::NativeTls(s) => s.get_ref(),
        MaybeTlsStream::Plain(s) => &*s,
        _ => return,
    };
    let _ = tcp.set_read_timeout(Some(poll));
}

/// Read messages from an open socket until it ends, sending the outbox's
/// messages and keeping it alive with pings meanwhile.
fn pump<S: std::io::Read + std::io::Write>(
    ws: &mut tungstenite::WebSocket<S>,
    outbox: &mpsc::Receiver<(String, String)>,
    on_event: &impl Fn(Event),
    timing: Timing,
    current: &impl Fn() -> bool,
) -> Ended {
    let mut heard = Instant::now();
    let mut pinged = Instant::now();
    loop {
        if !current() {
            let _ = ws.close(None);
            let _ = ws.flush();
            return Ended::Replaced;
        }
        while let Ok((topic, payload)) = outbox.try_recv() {
            if let Err(e) = ws.send(tungstenite::Message::text(envelope(&topic, &payload))) {
                return Ended::Dropped(format!("sending: {e}"));
            }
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
            }
            Err(e) => return Ended::Dropped(e.to_string()),
        }
    }
}

fn run(session: Arc<Session>, outbox: mpsc::Receiver<(String, String)>, on_event: impl Fn(Event)) {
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
                set_poll(&mut ws, TIMING.poll);
                let hello = envelope("onConnect", "");
                let ended = match ws.send(tungstenite::Message::text(hello)) {
                    Ok(()) => pump(&mut ws, &outbox, &on_event, TIMING, &current),
                    Err(e) => Ended::Dropped(e.to_string()),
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
        tcp.set_read_timeout(Some(QUICK.poll)).unwrap();
        tungstenite::client(format!("ws://{addr}/ws"), tcp)
            .unwrap()
            .0
    }

    #[test]
    fn a_quiet_server_that_answers_pings_stays_connected() {
        let (addr, server) = quiet_server(true);
        let mut ws = client(addr);
        let (_tx, rx) = mpsc::channel();
        let start = Instant::now();
        // Twice as long as silence is allowed: the pongs keep it alive.
        let current = || start.elapsed() < QUICK.dead_after * 2;
        assert_eq!(
            pump(&mut ws, &rx, &|_| {}, QUICK, &current),
            Ended::Replaced
        );
        server.join().unwrap();
    }

    #[test]
    fn a_server_that_stops_answering_is_dropped() {
        let (addr, server) = quiet_server(false);
        let mut ws = client(addr);
        let (_tx, rx) = mpsc::channel();
        let start = Instant::now();
        let current = || start.elapsed() < Duration::from_secs(5);
        let ended = pump(&mut ws, &rx, &|_| {}, QUICK, &current);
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
}
