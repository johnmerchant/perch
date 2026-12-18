//! Frigate's event WebSocket (`/ws`): camera state, activity, review
//! segments and stats, pushed as `{"topic": ..., "payload": ...}`. One
//! background thread per session keeps it open, reconnecting with backoff,
//! and hands each message to a callback; it ends when the session is no
//! longer current.

use crate::session::{self, Session};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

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

fn run(session: Arc<Session>, outbox: mpsc::Receiver<(String, String)>, on_event: impl Fn(Event)) {
    let mut backoff = Duration::from_secs(1);
    while still_current(&session) {
        match session.websocket("/ws") {
            Ok(mut ws) => {
                backoff = Duration::from_secs(1);
                on_event(Event::Connected(true));
                // Short reads, so outgoing messages and a session change are
                // noticed promptly.
                if let tungstenite::stream::MaybeTlsStream::NativeTls(s) = ws.get_mut() {
                    let _ = s
                        .get_ref()
                        .set_read_timeout(Some(Duration::from_millis(500)));
                } else if let tungstenite::stream::MaybeTlsStream::Plain(s) = ws.get_mut() {
                    let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
                }
                let hello = envelope("onConnect", "");
                if ws.send(tungstenite::Message::text(hello)).is_err() {
                    on_event(Event::Connected(false));
                    continue;
                }
                let mut idle = Duration::ZERO;
                loop {
                    if !still_current(&session) {
                        let _ = ws.close(None);
                        return;
                    }
                    while let Ok((topic, payload)) = outbox.try_recv() {
                        let _ = ws.send(tungstenite::Message::text(envelope(&topic, &payload)));
                    }
                    match ws.read() {
                        Ok(tungstenite::Message::Text(text)) => {
                            idle = Duration::ZERO;
                            if let Some((topic, payload)) = parse(&text) {
                                on_event(Event::Message { topic, payload });
                            }
                        }
                        Ok(tungstenite::Message::Close(_)) => break,
                        Ok(_) => idle = Duration::ZERO,
                        Err(tungstenite::Error::Io(e))
                            if matches!(
                                e.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                            ) =>
                        {
                            idle += Duration::from_millis(500);
                            // Frigate sends stats every few seconds; a long
                            // silence means a dead connection.
                            if idle > Duration::from_secs(90) {
                                break;
                            }
                        }
                        Err(e) => {
                            log::debug!("event socket: {e}");
                            break;
                        }
                    }
                }
                on_event(Event::Connected(false));
            }
            Err(e) => log::debug!("event socket: {e}"),
        }
        std::thread::sleep(backoff);
        backoff = (backoff * 2).min(Duration::from_secs(30));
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
}
