use crate::{matroska, pictures, preroll, session, stream_info};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use tiny_http::{Header, Response, Server, StatusCode};

const H264: &str = "avc1.640029,avc1.64002A,avc1.640033";
const H265: &str = "hvc1.1.6.L153.B0";
const AUDIO_FFMPEG_ALWAYS_DECODES: &str = "mp4a.40.2,mp4a.40.5,flac,opus";

static DECODES_H264: AtomicBool = AtomicBool::new(true);
static DECODES_H265: AtomicBool = AtomicBool::new(true);

static STREAMS_IN_UNDECODABLE_CODECS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
static WHY_STREAMS_FAILED: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

fn note_failure(stream: &str, why: &str) {
    let mut problems = crate::sync::lock(&WHY_STREAMS_FAILED);
    let same_as_last_try = problems.get(stream).map(String::as_str) == Some(why);
    if !same_as_last_try {
        log::warn!("live video {stream}: {why}");
        problems.insert(stream.to_owned(), why.to_owned());
    }
}

pub fn stream_of(url: &str) -> Option<String> {
    url.split_once("/live/")
        .map(|(_, stream)| percent_decode(stream))
}

pub fn problem(url: &str) -> String {
    let Some(stream) = stream_of(url) else {
        return String::new();
    };
    crate::sync::lock(&WHY_STREAMS_FAILED)
        .get(&stream)
        .map(String::as_str)
        .map(explain)
        .unwrap_or_default()
}

fn explain(why: &str) -> String {
    if why.contains("401") || why.contains("403") {
        format!("Frigate refused the live stream ({why})")
    } else if why.contains("404") {
        format!("Frigate has no such live stream ({why})")
    } else {
        why.to_owned()
    }
}

pub fn set_video_codecs(h264: bool, h265: bool) {
    DECODES_H264.store(h264, Ordering::Relaxed);
    DECODES_H265.store(h265, Ordering::Relaxed);
}

fn mse_codecs(h264: bool, h265: bool) -> String {
    [
        (h264, H264),
        (h265, H265),
        (true, AUDIO_FFMPEG_ALWAYS_DECODES),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .map(|(_, c)| *c)
    .collect::<Vec<_>>()
    .join(",")
}

pub fn unplayable(url: &str) -> bool {
    stream_of(url)
        .is_some_and(|stream| crate::sync::lock(&STREAMS_IN_UNDECODABLE_CODECS).contains(&stream))
}

struct Proxy {
    port: u16,
    secret: String,
}

static PROXY: OnceLock<Option<Proxy>> = OnceLock::new();

fn secret_from_other_local_users() -> Option<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    }))
}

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
    let secret = secret_from_other_local_users()?;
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

fn base() -> String {
    match PROXY.get() {
        Some(Some(p)) => format!("http://127.0.0.1:{}/{}", p.port, p.secret),
        _ => "http://127.0.0.1:0/none".to_owned(),
    }
}

pub fn media_url(path: &str) -> String {
    format!("{}/f{path}", base())
}

pub fn live_url(stream: &str) -> String {
    format!("{}/live/{}", base(), percent_encode(stream))
}

pub fn clip_url(id: i32) -> String {
    format!("{}/preroll/{id}", base())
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
    } else if let Some(id) = rest.strip_prefix("preroll/") {
        kept_clip(request, id)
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
    if status == 200
        && !resp
            .headers()
            .contains_key(pictures::STAND_IN_FOR_OFFLINE_HEADER)
    {
        let wanted_by_the_health_watch = pictures::wanted(path);
        if let Some(camera) = wanted_by_the_health_watch {
            let bytes = resp
                .into_body()
                .into_with_config()
                .limit(pictures::LARGEST_PICTURE_BYTES)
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

struct ChannelReader {
    rx: mpsc::Receiver<Vec<u8>>,
    repack: matroska::Repack,
    buf: Vec<u8>,
    pos: usize,
}

impl Read for ChannelReader {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        while self.pos >= self.buf.len() {
            let piece = self.rx.recv().ok();
            let Some(maybe_no_whole_frame) = piece.and_then(|p| self.repack.feed(p)) else {
                return Ok(0);
            };
            self.buf = maybe_no_whole_frame;
            self.pos = 0;
        }
        let n = out.len().min(self.buf.len() - self.pos);
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

fn byte_range(header: Option<&str>, len: u64) -> Option<(u64, u64)> {
    let last = len.checked_sub(1)?;
    let all = Some((0, last));
    let Some((from, to)) = header
        .and_then(|h| h.trim().strip_prefix("bytes="))
        .and_then(|r| r.split_once('-'))
    else {
        return all;
    };
    match (from.trim().parse::<u64>(), to.trim().parse::<u64>()) {
        (Ok(from), Ok(to)) => (from <= to && from <= last).then(|| (from, to.min(last))),
        (Ok(from), Err(_)) if to.trim().is_empty() => (from <= last).then_some((from, last)),
        (Err(_), Ok(n)) if from.trim().is_empty() => (n > 0).then(|| (len.saturating_sub(n), last)),
        _ => all,
    }
}

fn kept_clip(request: tiny_http::Request, id: &str) -> Result<(), session::BoxError> {
    let Some(clip) = id.parse().ok().and_then(preroll::clip) else {
        request.respond(Response::empty(404))?;
        return Ok(());
    };
    let len = clip.len();
    let range = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("range"))
        .map(|h| h.value.as_str().to_owned());
    let Some((from, to)) = byte_range(range.as_deref(), len) else {
        request.respond(Response::empty(416))?;
        return Ok(());
    };
    let mut headers: Vec<Header> = [
        ("content-type", "video/mp4"),
        ("cache-control", "no-store"),
        ("accept-ranges", "bytes"),
    ]
    .into_iter()
    .filter_map(|(k, v)| header(k, v))
    .collect();
    if range.is_some() {
        headers.extend(header("content-range", &format!("bytes {from}-{to}/{len}")));
    }
    let size = to - from + 1;
    let response = Response::new(
        StatusCode(if range.is_some() { 206 } else { 200 }),
        headers,
        clip.reader(from).take(size),
        usize::try_from(size).ok(),
        None,
    );
    let with_its_length_told = response.with_chunked_threshold(usize::MAX);
    request.respond(with_its_length_told)?;
    Ok(())
}

pub enum Refusal {
    Unreachable(String),
    Refused(String),
    Closed,
    Broken(tungstenite::Error),
}

pub fn dial(s: &session::Session, stream: &str) -> Result<session::Socket, Refusal> {
    let path = format!("/live/mse/api/ws?src={}", percent_encode(stream));
    s.websocket(&path).map_err(|e| {
        note_failure(stream, &e.to_string());
        Refusal::Unreachable(e.to_string())
    })
}

pub fn negotiate(ws: &mut session::Socket, stream: &str) -> Result<Option<Vec<u8>>, Refusal> {
    let codecs = mse_codecs(
        DECODES_H264.load(Ordering::Relaxed),
        DECODES_H265.load(Ordering::Relaxed),
    );
    ws.send(tungstenite::Message::text(
        serde_json::json!({ "type": "mse", "value": codecs }).to_string(),
    ))
    .map_err(Refusal::Broken)?;
    loop {
        match ws.read().map_err(Refusal::Broken)? {
            tungstenite::Message::Text(t) => {
                let v: serde_json::Value = serde_json::from_str(&t).unwrap_or_default();
                if v["type"] == "mse" {
                    crate::sync::lock(&STREAMS_IN_UNDECODABLE_CODECS).remove(stream);
                    if crate::sync::lock(&WHY_STREAMS_FAILED)
                        .remove(stream)
                        .is_some()
                    {
                        log::info!("live video {stream}: playing again");
                    }
                    return Ok(None);
                }
                log::debug!("live {stream}: {t}");
                if v["type"] == "error" {
                    let message = v["value"].as_str().unwrap_or("").to_owned();
                    if message.to_lowercase().contains("codec") {
                        crate::sync::lock(&STREAMS_IN_UNDECODABLE_CODECS).insert(stream.to_owned());
                    }
                    note_failure(stream, &format!("go2rtc: {message}"));
                    let _ = ws.close(None);
                    return Err(Refusal::Refused(message));
                }
            }
            tungstenite::Message::Binary(data) => return Ok(Some(data.to_vec())),
            tungstenite::Message::Close(_) => return Err(Refusal::Closed),
            _ => {}
        }
    }
}

fn stream_video(
    request: tiny_http::Request,
    stream: &str,
    rx: mpsc::Receiver<Vec<u8>>,
) -> Result<(), session::BoxError> {
    let reader = ChannelReader {
        rx,
        repack: matroska::Repack::measured(stream_info::open(stream)),
        buf: Vec::new(),
        pos: 0,
    };
    let headers: Vec<Header> = [
        ("content-type", "application/octet-stream"),
        ("cache-control", "no-store"),
    ]
    .into_iter()
    .filter_map(|(k, v)| header(k, v))
    .collect();
    request.respond(Response::new(StatusCode(200), headers, reader, None, None))?;
    Ok(())
}

const CHUNKS_BEFORE_THE_BRIDGE_BLOCKS: usize = 256;

fn live(request: tiny_http::Request, stream: &str) -> Result<(), session::BoxError> {
    let Some(s) = session::current() else {
        request.respond(Response::empty(503))?;
        return Ok(());
    };
    let already_downloading = preroll::join(stream);
    if let Some(rx) = already_downloading {
        return stream_video(request, stream, rx);
    }
    let opened = dial(&s, stream).and_then(|mut ws| {
        let first = negotiate(&mut ws, stream)?;
        Ok((ws, first))
    });
    let (mut ws, first) = match opened {
        Ok(opened) => opened,
        Err(Refusal::Unreachable(e)) => {
            request.respond(Response::from_string(e).with_status_code(502))?;
            return Ok(());
        }
        Err(Refusal::Refused(message)) => {
            request.respond(Response::from_string(message).with_status_code(415))?;
            return Ok(());
        }
        Err(Refusal::Closed) => {
            request.respond(Response::empty(502))?;
            return Ok(());
        }
        Err(Refusal::Broken(e)) => return Err(e.into()),
    };
    let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(CHUNKS_BEFORE_THE_BRIDGE_BLOCKS);
    if let Some(data) = first {
        let _ = tx.send(data);
    }
    let stream_name = stream.to_owned();
    std::thread::spawn(move || {
        loop {
            match ws.read() {
                Ok(tungstenite::Message::Binary(data)) => {
                    let player_is_reading = hand_on(&tx, data.to_vec());
                    if !player_is_reading {
                        break;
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
    stream_video(request, stream, rx)
}

const PLAYER_STALLED_AFTER: std::time::Duration = std::time::Duration::from_secs(20);

fn hand_on(tx: &mpsc::SyncSender<Vec<u8>>, data: Vec<u8>) -> bool {
    let since = std::time::Instant::now();
    let mut data = data;
    loop {
        match tx.try_send(data) {
            Ok(()) => return true,
            Err(mpsc::TrySendError::Disconnected(_)) => return false,
            Err(mpsc::TrySendError::Full(back)) => {
                if since.elapsed() >= PLAYER_STALLED_AFTER {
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
        note_failure("problem cam", "HTTP error: 401 Unauthorized");
        assert!(
            problem(&url).starts_with("Frigate refused"),
            "{}",
            problem(&url)
        );
        note_failure("problem cam", "IO error: connection refused");
        assert_eq!(problem(&url), "IO error: connection refused");
        crate::sync::lock(&WHY_STREAMS_FAILED).remove("problem cam");
        assert_eq!(problem(&url), "");
    }

    #[test]
    fn a_percent_before_a_multi_byte_character_is_kept() {
        assert_eq!(percent_decode("%🐦"), "%🐦");
        assert_eq!(percent_decode("a%4"), "a%4");
        assert_eq!(percent_decode("%41%2f"), "A/");
    }

    #[test]
    fn a_range_that_is_not_one_plain_range_is_the_whole_clip() {
        let r = |h: &str| byte_range(Some(h), 100);
        assert_eq!(byte_range(None, 100), Some((0, 99)));
        assert_eq!(r("bytes=0-"), Some((0, 99)));
        assert_eq!(r("bytes=10-19"), Some((10, 19)));
        assert_eq!(r("bytes=90-900"), Some((90, 99)));
        assert_eq!(r("bytes=-10"), Some((90, 99)));
        assert_eq!(r("bytes=-900"), Some((0, 99)));
        assert_eq!(r("bytes=100-"), None);
        assert_eq!(r("bytes=20-10"), None);
        assert_eq!(r("bytes=-0"), None);
        for odd in [
            "",
            "bytes=",
            "bytes=-",
            "bytes=a-b",
            "bytes=0-1,5-6",
            "lines=1-2",
        ] {
            assert_eq!(r(odd), Some((0, 99)), "{odd}");
        }
        assert_eq!(byte_range(None, 0), None);
    }

    #[test]
    fn only_video_codecs_that_decode_are_offered() {
        assert_eq!(
            mse_codecs(true, true),
            format!("{H264},{H265},{AUDIO_FFMPEG_ALWAYS_DECODES}")
        );
        assert_eq!(
            mse_codecs(true, false),
            format!("{H264},{AUDIO_FFMPEG_ALWAYS_DECODES}")
        );
        assert_eq!(mse_codecs(false, false), AUDIO_FFMPEG_ALWAYS_DECODES);
    }

    #[test]
    fn percent_round_trip() {
        for s in ["front", "back yard", "a/b%c", "ünï"] {
            assert_eq!(percent_decode(&percent_encode(s)), s);
        }
        assert_eq!(percent_encode("back yard"), "back%20yard");
    }
}
