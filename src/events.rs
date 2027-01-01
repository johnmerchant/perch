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

struct Outgoing {
    topic: String,
    payload: String,
    given_at: Instant,
}

struct Shared {
    wake: Option<EventFd>,
    pending: AtomicUsize,
    ptz_topics_moving: Mutex<BTreeSet<String>>,
}

#[derive(Clone)]
struct Outbox {
    tx: mpsc::Sender<Outgoing>,
    shared: Arc<Shared>,
}

struct Inbox {
    rx: mpsc::Receiver<Outgoing>,
    shared: Arc<Shared>,
}

static OUTBOX: Mutex<Option<Outbox>> = Mutex::new(None);

const STALE_MOVE: Duration = Duration::from_secs(1);

fn channel() -> (Outbox, Inbox) {
    let none_when_out_of_descriptors =
        EventFd::from_flags(EfdFlags::EFD_CLOEXEC | EfdFlags::EFD_NONBLOCK).ok();
    channel_woken_by(none_when_out_of_descriptors)
}

fn channel_woken_by(wake: Option<EventFd>) -> (Outbox, Inbox) {
    let (tx, rx) = mpsc::channel();
    let shared = Arc::new(Shared {
        wake,
        pending: AtomicUsize::new(0),
        ptz_topics_moving: Mutex::default(),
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
            given_at: Instant::now(),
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

    fn settled(&self) -> bool {
        self.shared.pending.load(Ordering::SeqCst) == 0
            && lock(&self.shared.ptz_topics_moving).is_empty()
    }
}

pub fn publish(topic: &str, payload: &str) {
    if let Some(outbox) = &*lock(&OUTBOX) {
        outbox.send(topic, payload);
    }
}

pub fn close() {
    if let Some(outbox) = lock(&OUTBOX).take() {
        outbox.wake();
    }
}

pub fn settle() {
    const SETTLE_WITHIN: Duration = Duration::from_secs(1);
    let Some(outbox) = lock(&OUTBOX).clone() else {
        return;
    };
    for topic in lock(&outbox.shared.ptz_topics_moving).clone() {
        outbox.send(&topic, "STOP");
    }
    let until = Instant::now() + SETTLE_WITHIN;
    while !outbox.settled() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn starts_moving_until_stopped(topic: &str, payload: &str) -> bool {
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

#[derive(Clone, Copy)]
struct Timing {
    look_at_session_every: Duration,
    keep_alive_ping_every: Duration,
    dead_after_silence_of: Duration,
}

const TIMING: Timing = Timing {
    look_at_session_every: Duration::from_secs(15),
    keep_alive_ping_every: Duration::from_secs(15),
    dead_after_silence_of: Duration::from_secs(45),
};

const FIRST_RETRY_AFTER: Duration = Duration::from_millis(250);
const MAX_BACKOFF: Duration = Duration::from_secs(15);
pub const HEALTHY: Duration = Duration::from_secs(30);

#[derive(Debug, PartialEq)]
enum Ended {
    Replaced,
    Dropped(String),
}

fn read_at_once_but_let_writes_wait(tcp: &std::net::TcpStream) {
    let _ = tcp.set_read_timeout(Some(Duration::from_millis(1)));
}

const LOOK_WHEN_NOTHING_WAKES_US_EVERY: Duration = Duration::from_millis(500);

fn wait(tcp: &std::net::TcpStream, inbox: &Inbox, most: Duration) {
    let most = if inbox.shared.wake.is_some() {
        most
    } else {
        most.min(LOOK_WHEN_NOTHING_WAKES_US_EVERY)
    };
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
        const PAUSE_RATHER_THAN_SPIN: Duration = Duration::from_millis(100);
        std::thread::sleep(PAUSE_RATHER_THAN_SPIN);
    }
}

type Sent = Result<(), Box<tungstenite::Error>>;

fn send<S: std::io::Read + std::io::Write>(
    ws: &mut tungstenite::WebSocket<S>,
    shared: &Shared,
    topic: &str,
    payload: &str,
) -> Sent {
    let may_move_even_if_sending_fails = starts_moving_until_stopped(topic, payload);
    if may_move_even_if_sending_fails {
        lock(&shared.ptz_topics_moving).insert(topic.to_owned());
    }
    ws.send(tungstenite::Message::text(envelope(topic, payload)))?;
    if payload == "STOP" {
        lock(&shared.ptz_topics_moving).remove(topic);
    }
    Ok(())
}

fn send_waiting<S: std::io::Read + std::io::Write>(
    ws: &mut tungstenite::WebSocket<S>,
    inbox: &Inbox,
) -> Sent {
    while let Ok(m) = inbox.rx.try_recv() {
        let stale =
            starts_moving_until_stopped(&m.topic, &m.payload) && m.given_at.elapsed() > STALE_MOVE;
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

fn stop_moving<S: std::io::Read + std::io::Write>(
    ws: &mut tungstenite::WebSocket<S>,
    shared: &Shared,
) -> Sent {
    let moving = lock(&shared.ptz_topics_moving).clone();
    for topic in moving {
        send(ws, shared, &topic, "STOP")?;
    }
    Ok(())
}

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
        if pinged.elapsed() >= timing.keep_alive_ping_every {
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
                if heard.elapsed() > timing.dead_after_silence_of {
                    return Ended::Dropped(format!(
                        "nothing heard for {} seconds",
                        timing.dead_after_silence_of.as_secs()
                    ));
                }
                let until_ping = timing
                    .keep_alive_ping_every
                    .saturating_sub(pinged.elapsed())
                    .max(Duration::from_millis(1));
                wait(tcp, inbox, timing.look_at_session_every.min(until_ping));
            }
            Err(e) => return Ended::Dropped(e.to_string()),
        }
    }
}

fn run(session: Arc<Session>, inbox: &Inbox, on_event: impl Fn(Event)) {
    let current = || still_current(&session);
    let mut last_reported_up = false;
    let mut backoff = Duration::ZERO;
    let mut failure_logged = false;
    while current() {
        match session.websocket("/ws") {
            Ok(mut ws) => {
                let opened = Instant::now();
                if !last_reported_up {
                    on_event(Event::Connected(true));
                    last_reported_up = true;
                }
                if failure_logged {
                    log::info!("event socket: connected again");
                }
                let hello = envelope("onConnect", "");
                let tcp = session::tcp(&ws).and_then(|t| t.try_clone().ok());
                let ended = match (ws.send(tungstenite::Message::text(hello)), tcp) {
                    (Ok(()), Some(tcp)) => {
                        read_at_once_but_let_writes_wait(&tcp);
                        pump(&mut ws, &tcp, inbox, &on_event, TIMING, &current)
                    }
                    (Ok(()), None) => Ended::Dropped("no connection to wait on".to_owned()),
                    (Err(e), _) => Ended::Dropped(e.to_string()),
                };
                match ended {
                    Ended::Replaced => return,
                    Ended::Dropped(why) => {
                        log::warn!("event socket: {why}; reconnecting");
                        failure_logged = true;
                    }
                }
                backoff = if opened.elapsed() >= HEALTHY {
                    Duration::ZERO
                } else {
                    next_backoff(backoff)
                };
            }
            Err(e) => {
                if last_reported_up {
                    on_event(Event::Connected(false));
                    last_reported_up = false;
                }
                if failure_logged {
                    log::debug!("event socket: {e}");
                } else {
                    log::warn!("event socket: could not connect: {e}");
                    failure_logged = true;
                }
                backoff = next_backoff(backoff);
            }
        }
        std::thread::sleep(backoff);
    }
}

fn next_backoff(last: Duration) -> Duration {
    if last.is_zero() {
        FIRST_RETRY_AFTER
    } else {
        (last * 2).min(MAX_BACKOFF)
    }
}

fn envelope(topic: &str, payload: &str) -> String {
    serde_json::json!({ "topic": topic, "payload": payload }).to_string()
}

pub(crate) fn parse(text: &str) -> Option<(String, String)> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let topic = v.get("topic")?.as_str()?.to_owned();
    let payload = match v.get("payload") {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(not_text) => not_text.to_string(),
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
        assert!(parse("not json").is_none());
    }

    #[test]
    fn a_payload_that_is_not_a_string_is_passed_on_as_json() {
        let (_, p) = parse(r#"{"topic":"front/all","payload":3}"#).unwrap();
        assert_eq!(p, "3");
    }

    const QUICK: Timing = Timing {
        look_at_session_every: Duration::from_millis(20),
        keep_alive_ping_every: Duration::from_millis(100),
        dead_after_silence_of: Duration::from_millis(400),
    };

    fn quiet_server(answers_pings: bool) -> (std::net::SocketAddr, std::thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (tcp, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(tcp).unwrap();
            let until = Instant::now() + Duration::from_millis(1500);
            while Instant::now() < until {
                if answers_pings {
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
        let (after_handshake, _) = tungstenite::client(format!("ws://{addr}/ws"), tcp).unwrap();
        read_at_once_but_let_writes_wait(after_handshake.get_ref());
        after_handshake
    }

    #[test]
    fn a_quiet_server_that_answers_pings_stays_connected() {
        let (addr, server) = quiet_server(true);
        let mut ws = client(addr);
        let tcp = ws.get_ref().try_clone().unwrap();
        let (_outbox, inbox) = channel();
        let start = Instant::now();
        let longer_than_silence_is_allowed = QUICK.dead_after_silence_of * 2;
        let current = || start.elapsed() < longer_than_silence_is_allowed;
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

    fn server_hearing_ptz(
        connections: usize,
        hangs_up_after_messages: usize,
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
                for _ in 0..hangs_up_after_messages {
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
        look_at_session_every: Duration::from_secs(2),
        keep_alive_ping_every: Duration::from_secs(60),
        dead_after_silence_of: Duration::from_secs(60),
    };

    #[test]
    fn messages_leave_at_once_and_a_session_that_ends_stops_its_cameras() {
        let (addr, heard, server) = server_hearing_ptz(1, 10);
        let mut ws = client(addr);
        let tcp = ws.get_ref().try_clone().unwrap();
        let (outbox, inbox) = channel();
        let ended = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let done = Arc::clone(&ended);
        let pumping = std::thread::spawn(move || {
            let current = || !done.load(Ordering::SeqCst);
            pump(&mut ws, &tcp, &inbox, &|_| {}, SLOW, &current)
        });
        let until_it_waits = Duration::from_millis(200);
        std::thread::sleep(until_it_waits);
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
        let (addr, heard, server) = server_hearing_ptz(2, 1);
        let (outbox, inbox) = channel();
        let mut ws = client(addr);
        let tcp = ws.get_ref().try_clone().unwrap();
        outbox.send("drive/ptz", "ZOOM_IN");
        let ended = pump(&mut ws, &tcp, &inbox, &|_| {}, QUICK, &|| true);
        assert!(matches!(ended, Ended::Dropped(_)));
        let asked_while_disconnected = "MOVE_UP";
        outbox.send("drive/ptz", asked_while_disconnected);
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
    fn without_a_descriptor_to_wake_it_messages_go_at_the_next_look() {
        let (addr, heard, server) = server_hearing_ptz(1, 1);
        let mut ws = client(addr);
        let tcp = ws.get_ref().try_clone().unwrap();
        let (outbox, inbox) = channel_woken_by(None);
        let pumping =
            std::thread::spawn(move || pump(&mut ws, &tcp, &inbox, &|_| {}, QUICK, &|| true));
        outbox.send("drive/ptz", "STOP");
        let (_, what) = heard.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(what, "STOP");
        assert!(matches!(pumping.join().unwrap(), Ended::Dropped(_)));
        server.join().unwrap();
    }

    #[test]
    fn only_moves_and_zooms_need_a_stop() {
        assert!(starts_moving_until_stopped("drive/ptz", "MOVE_LEFT"));
        assert!(starts_moving_until_stopped("drive/ptz", "ZOOM_OUT"));
        assert!(!starts_moving_until_stopped("drive/ptz", "preset_gate"));
        assert!(!starts_moving_until_stopped("drive/ptz", "STOP"));
        assert!(!starts_moving_until_stopped("drive/detect/set", "ON"));
    }
}
