//! A loopback HTTP server for Qt's media player, which cannot send Frigate's
//! login token. It listens on 127.0.0.1 on a random port, answers only paths
//! under a random secret (so other local users cannot borrow the session),
//! and serves:
//!
//! - `/<secret>/f/<path>`: GET `<path>` from Frigate with the token, passing
//!   Range through so clips seek and HLS (`/vod/...`) works.
//! - `/<secret>/live/<stream>`: a camera's live stream as one endless
//!   fragmented MP4, bridged from go2rtc's MSE WebSocket.

use crate::{pictures, session};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use tiny_http::{Header, Response, Server, StatusCode};

/// The codecs offered to go2rtc: H.264 and H.265 video only where this
/// system's `FFmpeg` decodes them (see `set_video_codecs`), and the audio
/// codecs it always has.
const H264: &str = "avc1.640029,avc1.64002A,avc1.640033";
const H265: &str = "hvc1.1.6.L153.B0";
const AUDIO: &str = "mp4a.40.2,mp4a.40.5,flac,opus";

static DECODES_H264: AtomicBool = AtomicBool::new(true);
static DECODES_H265: AtomicBool = AtomicBool::new(true);

/// Streams go2rtc could not send in any codec offered: they need a codec
/// this system cannot decode.
static UNPLAYABLE: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
/// Why each live stream last failed to open, until it opens.
static PROBLEMS: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

/// Note why `stream` failed to open, logging it when the reason is new
/// (the player retries, and the log needn't repeat every time).
fn failed(stream: &str, why: &str) {
    let mut problems = crate::sync::lock(&PROBLEMS);
    if problems.get(stream).map(String::as_str) != Some(why) {
        log::warn!("live video {stream}: {why}");
        problems.insert(stream.to_owned(), why.to_owned());
    }
}

/// Why the live stream at `url` (a `live_url`) last failed to open, in
/// words for the tile; empty when it has not failed.
pub fn problem(url: &str) -> String {
    let Some((_, stream)) = url.split_once("/live/") else {
        return String::new();
    };
    crate::sync::lock(&PROBLEMS)
        .get(&percent_decode(stream))
        .map(String::as_str)
        .map(explain)
        .unwrap_or_default()
}

/// A WebSocket failure as the tile says it.
fn explain(why: &str) -> String {
    if why.contains("401") || why.contains("403") {
        format!("Frigate refused the live stream ({why})")
    } else if why.contains("404") {
        format!("Frigate has no such live stream ({why})")
    } else {
        why.to_owned()
    }
}

/// Which video codecs the media player can decode.
pub fn set_video_codecs(h264: bool, h265: bool) {
    DECODES_H264.store(h264, Ordering::Relaxed);
    DECODES_H265.store(h265, Ordering::Relaxed);
}

fn mse_codecs(h264: bool, h265: bool) -> String {
    [(h264, H264), (h265, H265), (true, AUDIO)]
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, c)| *c)
        .collect::<Vec<_>>()
        .join(",")
}

/// The stream a live URL plays needs a codec this system cannot decode.
pub fn unplayable(url: &str) -> bool {
    url.split_once("/live/")
        .is_some_and(|(_, stream)| crate::sync::lock(&UNPLAYABLE).contains(&percent_decode(stream)))
}

struct Proxy {
    port: u16,
    secret: String,
}

static PROXY: OnceLock<Option<Proxy>> = OnceLock::new();

fn random_secret() -> Option<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    }))
}

/// Start the server once; later calls do nothing. If it cannot start, live
/// video and recordings fail to open (and say so) rather than Perch.
pub fn start() {
    PROXY.get_or_init(|| {
        let proxy = serve();
        if proxy.is_none() {
            log::error!("the media proxy could not start: video will not play");
        }
        proxy
    });
}

fn serve() -> Option<Proxy> {
    let server = Server::http("127.0.0.1:0").ok()?;
    let port = server.server_addr().to_ip()?.port();
    // Without a secret other local users could borrow the session.
    let secret = random_secret()?;
    let prefix = format!("/{secret}/");
    std::thread::Builder::new()
        .name("media-proxy".into())
        .spawn(move || {
            for request in server.incoming_requests() {
                let prefix = prefix.clone();
                std::thread::spawn(move || handle(request, &prefix));
            }
        })
        .ok()?;
    Some(Proxy { port, secret })
}

/// Where the proxy answers; port 0 (nothing) if it is not running.
fn base() -> String {
    match PROXY.get() {
        Some(Some(p)) => format!("http://127.0.0.1:{}/{}", p.port, p.secret),
        _ => "http://127.0.0.1:0/none".to_owned(),
    }
}

/// A URL the media player can open for a Frigate path such as
/// `/vod/front/start/1/end/2/index.m3u8`.
pub fn media_url(path: &str) -> String {
    format!("{}/f{path}", base())
}

pub fn live_url(stream: &str) -> String {
    format!("{}/live/{}", base(), percent_encode(stream))
}

fn handle(request: tiny_http::Request, prefix: &str) {
    let url = request.url().to_owned();
    let Some(rest) = url.strip_prefix(prefix) else {
        let _ = request.respond(Response::empty(404));
        return;
    };
    let result = if let Some(path) = rest.strip_prefix('f') {
        forward(request, path)
    } else if let Some(stream) = rest.strip_prefix("live/") {
        live(request, &percent_decode(stream))
    } else {
        request.respond(Response::empty(404)).map_err(Into::into)
    };
    if let Err(e) = result {
        log::debug!("media proxy {url}: {e}");
    }
}

fn header(name: &str, value: &str) -> Option<Header> {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).ok()
}

fn forward(request: tiny_http::Request, path: &str) -> Result<(), session::BoxError> {
    if !path.starts_with('/') || request.method() != &tiny_http::Method::Get {
        request.respond(Response::empty(400))?;
        return Ok(());
    }
    let Some(s) = session::current() else {
        request.respond(Response::empty(503))?;
        return Ok(());
    };
    let range = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("range"))
        .map(|h| h.value.as_str().to_owned());
    let mut headers = vec![("accept-encoding", "identity")];
    if let Some(r) = &range {
        headers.push(("range", r.as_str()));
    }
    let resp = match s.send("GET", path, None, &headers) {
        Ok(r) => r,
        Err(e) => {
            request.respond(Response::from_string(e.to_string()).with_status_code(502))?;
            return Ok(());
        }
    };
    let status = resp.status().as_u16();
    let mut out_headers = Vec::new();
    let mut length = None;
    for name in [
        "content-type",
        "content-range",
        "accept-ranges",
        "content-length",
    ] {
        if let Some(v) = resp.headers().get(name).and_then(|v| v.to_str().ok()) {
            if name == "content-length" {
                length = v.parse::<usize>().ok();
            } else if let Some(h) = header(name, v) {
                out_headers.push(h);
            }
        }
    }
    // A camera's latest picture, wanted by the health watch too: keep it.
    if status == 200 && !resp.headers().contains_key(pictures::OFFLINE_HEADER) {
        if let Some(camera) = pictures::wanted(path) {
            let bytes = resp
                .into_body()
                .into_with_config()
                .limit(pictures::LARGEST)
                .read_to_vec()?;
            pictures::offer(&camera, &bytes);
            let length = bytes.len();
            let body = std::io::Cursor::new(bytes);
            request.respond(Response::new(
                StatusCode(status),
                out_headers,
                body,
                Some(length),
                None,
            ))?;
            return Ok(());
        }
    }
    let body = resp.into_body().into_with_config().limit(u64::MAX).reader();
    request.respond(Response::new(
        StatusCode(status),
        out_headers,
        body,
        length,
        None,
    ))?;
    Ok(())
}

/// Bytes from a channel, as a reader the HTTP response can stream.
struct ChannelReader {
    rx: mpsc::Receiver<Vec<u8>>,
    buf: Vec<u8>,
    pos: usize,
}

impl Read for ChannelReader {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.buf.len() {
            match self.rx.recv() {
                Ok(chunk) => {
                    self.buf = chunk;
                    self.pos = 0;
                }
                Err(_) => return Ok(0),
            }
        }
        let n = out.len().min(self.buf.len() - self.pos);
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

fn live(request: tiny_http::Request, stream: &str) -> Result<(), session::BoxError> {
    let Some(s) = session::current() else {
        request.respond(Response::empty(503))?;
        return Ok(());
    };
    let path = format!("/live/mse/api/ws?src={}", percent_encode(stream));
    let mut ws = match s.websocket(&path) {
        Ok(ws) => ws,
        Err(e) => {
            // Frigate (go2rtc) could not be reached for it: the player
            // tries again, backing off, and the tile says why.
            failed(stream, &e.to_string());
            request.respond(Response::from_string(e.to_string()).with_status_code(502))?;
            return Ok(());
        }
    };
    let codecs = mse_codecs(
        DECODES_H264.load(Ordering::Relaxed),
        DECODES_H265.load(Ordering::Relaxed),
    );
    ws.send(tungstenite::Message::text(
        serde_json::json!({ "type": "mse", "value": codecs }).to_string(),
    ))?;
    // go2rtc answers with the codec it chose, or an error when the camera's
    // codec is not among those offered: tell the player before any video.
    let mut first = None;
    loop {
        match ws.read()? {
            tungstenite::Message::Text(t) => {
                let v: serde_json::Value = serde_json::from_str(&t).unwrap_or_default();
                if v["type"] == "mse" {
                    crate::sync::lock(&UNPLAYABLE).remove(stream);
                    if crate::sync::lock(&PROBLEMS).remove(stream).is_some() {
                        log::info!("live video {stream}: playing again");
                    }
                    break;
                }
                log::debug!("live {stream}: {t}");
                if v["type"] == "error" {
                    let message = v["value"].as_str().unwrap_or("").to_owned();
                    if message.to_lowercase().contains("codec") {
                        crate::sync::lock(&UNPLAYABLE).insert(stream.to_owned());
                    }
                    failed(stream, &format!("go2rtc: {message}"));
                    request.respond(Response::from_string(message).with_status_code(415))?;
                    let _ = ws.close(None);
                    return Ok(());
                }
            }
            tungstenite::Message::Binary(data) => {
                first = Some(data.to_vec());
                break;
            }
            tungstenite::Message::Close(_) => {
                request.respond(Response::empty(502))?;
                return Ok(());
            }
            _ => {}
        }
    }
    // A few seconds of video at most; if the player stops reading, the
    // bridge blocks rather than buffering without bound.
    let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(256);
    if let Some(data) = first {
        let _ = tx.send(data);
    }
    let stream_name = stream.to_owned();
    std::thread::spawn(move || {
        loop {
            match ws.read() {
                Ok(tungstenite::Message::Binary(data)) => {
                    if !hand_on(&tx, data.to_vec()) {
                        break; // the player hung up, or stopped reading
                    }
                }
                Ok(tungstenite::Message::Text(t)) => {
                    log::debug!("live {stream_name}: {t}");
                    if t.contains("\"error\"") {
                        break;
                    }
                }
                Ok(tungstenite::Message::Close(_)) => break,
                Ok(_) => {}
                Err(e) => {
                    log::debug!("live {stream_name}: {e}");
                    break;
                }
            }
        }
        let _ = ws.close(None);
    });
    let reader = ChannelReader {
        rx,
        buf: Vec::new(),
        pos: 0,
    };
    let headers: Vec<Header> = [("content-type", "video/mp4"), ("cache-control", "no-store")]
        .into_iter()
        .filter_map(|(k, v)| header(k, v))
        .collect();
    request.respond(Response::new(StatusCode(200), headers, reader, None, None))?;
    Ok(())
}

/// How long a live bridge waits for a player that has stopped reading
/// (paused, or stuck) before it lets go of Frigate's stream.
const STALLED: std::time::Duration = std::time::Duration::from_secs(20);

/// Pass a chunk to the player; false once it has hung up or not taken
/// anything for `STALLED`, so no bridge holds a stream open for nobody.
fn hand_on(tx: &mpsc::SyncSender<Vec<u8>>, data: Vec<u8>) -> bool {
    let since = std::time::Instant::now();
    let mut data = data;
    loop {
        match tx.try_send(data) {
            Ok(()) => return true,
            Err(mpsc::TrySendError::Disconnected(_)) => return false,
            Err(mpsc::TrySendError::Full(back)) => {
                if since.elapsed() >= STALLED {
                    return false;
                }
                data = back;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }
}

pub(crate) fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub(crate) fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        // On bytes: "%" may be followed by part of a multi-byte character,
        // and slicing the str there would panic.
        if bytes[i] == b'%' {
            let hex = |at: usize| bytes.get(at).and_then(|b| char::from(*b).to_digit(16));
            if let (Some(hi), Some(lo)) = (hex(i + 1), hex(i + 2)) {
                out.extend(u8::try_from(hi * 16 + lo));
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bridge_lets_go_of_a_player_that_hung_up() {
        let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(1);
        assert!(hand_on(&tx, vec![1]));
        drop(rx);
        assert!(!hand_on(&tx, vec![2]));
    }

    #[test]
    fn a_live_stream_says_why_it_failed_until_it_plays() {
        let url = live_url("problem cam");
        assert_eq!(problem(&url), "");
        failed("problem cam", "HTTP error: 401 Unauthorized");
        assert!(
            problem(&url).starts_with("Frigate refused"),
            "{}",
            problem(&url)
        );
        failed("problem cam", "IO error: connection refused");
        assert_eq!(problem(&url), "IO error: connection refused");
        crate::sync::lock(&PROBLEMS).remove("problem cam");
        assert_eq!(problem(&url), "");
    }

    #[test]
    fn decodes_percent_before_any_character() {
        assert_eq!(percent_decode("%🐦"), "%🐦");
        assert_eq!(percent_decode("a%4"), "a%4");
        assert_eq!(percent_decode("%41%2f"), "A/");
    }

    #[test]
    fn codecs_offered() {
        assert_eq!(mse_codecs(true, true), format!("{H264},{H265},{AUDIO}"));
        assert_eq!(mse_codecs(true, false), format!("{H264},{AUDIO}"));
        assert_eq!(mse_codecs(false, false), AUDIO);
    }

    #[test]
    fn percent_round_trip() {
        for s in ["front", "back yard", "a/b%c", "ünï"] {
            assert_eq!(percent_decode(&percent_encode(s)), s);
        }
        assert_eq!(percent_encode("back yard"), "back%20yard");
    }
}
