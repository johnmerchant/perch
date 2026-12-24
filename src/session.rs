//! The connection to one Frigate server: its address, the login token, and
//! an authenticated way to send any request. Everything that talks to
//! Frigate (QML requests, the media proxy, the event socket) goes through
//! the current session, so a token that expires is renewed in one place.

use std::io::Read;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use ureq::http;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// A WebSocket to Frigate.
pub type Socket = tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>;

const KEYRING_SERVICE: &str = "perch";

pub struct Session {
    /// e.g. `https://frigate.example`, without a trailing slash: the
    /// address in use, home or away.
    pub base: String,
    pub user: String,
    /// The address the saved password is filed under: the server's home
    /// address, whichever is in use.
    pub key: String,
    /// The server's custom headers (a proxy's access token, say), sent with
    /// every request. Secret: never logged.
    headers: Vec<(String, String)>,
    token: RwLock<Option<String>>,
    /// Held while logging in, so concurrent 401s cause one login.
    login_lock: Mutex<()>,
    agent: ureq::Agent,
}

static CURRENT: RwLock<Option<Arc<Session>>> = RwLock::new(None);

/// The session in use, if connected.
pub fn current() -> Option<Arc<Session>> {
    crate::sync::read(&CURRENT).clone()
}

pub fn set_current(session: Option<Arc<Session>>) {
    *crate::sync::write(&CURRENT) = session;
}

/// TLS for the WebSocket connections, through the system's OpenSSL and its
/// certificates (so a homelab CA works); ureq is set up the same way. One
/// for them all, made once: each live stream used to load the system's
/// certificates again.
fn tls_connector() -> Result<native_tls::TlsConnector, BoxError> {
    static TLS: std::sync::OnceLock<Result<native_tls::TlsConnector, String>> =
        std::sync::OnceLock::new();
    TLS.get_or_init(|| native_tls::TlsConnector::new().map_err(|e| e.to_string()))
        .clone()
        .map_err(Into::into)
}

/// Set up OpenSSL before any other thread, or Qt, uses it. Made first,
/// it is told not to tear itself down when the process exits
/// (`OPENSSL_INIT_NO_ATEXIT`, as the openssl crate asks): otherwise a
/// stream still running on another thread as Perch quits finds OpenSSL
/// freed under it and crashes in libcrypto.
pub fn init_tls() {
    if let Err(e) = tls_connector() {
        log::warn!("TLS is not available: {e}");
    }
}

pub fn agent(connect: Duration, recv: Duration) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .http_status_as_error(false)
        .timeout_connect(Some(connect))
        .timeout_recv_response(Some(recv))
        .build()
        .into()
}

/// Whether a Frigate (or a proxy in front of one) answers at `base` within
/// `wait`: any HTTP answer to `/api/version` counts, a refusal too.
pub fn answers(base: &str, headers: &[(String, String)], wait: Duration) -> bool {
    let agent = agent(wait, wait);
    let mut req = agent.get(format!("{}/api/version", normalize_base(base)));
    for (k, v) in headers {
        req = req.header(k, v);
    }
    req.call().is_ok()
}

impl Session {
    pub fn new(base: &str, user: &str, key: &str, headers: Vec<(String, String)>) -> Arc<Self> {
        Arc::new(Self {
            base: normalize_base(base),
            user: user.to_owned(),
            key: normalize_base(key),
            headers,
            token: RwLock::new(None),
            login_lock: Mutex::new(()),
            agent: agent(Duration::from_secs(10), Duration::from_secs(30)),
        })
    }

    /// The same login at another of the server's addresses.
    pub fn moved(&self, base: &str) -> Arc<Self> {
        let s = Self::new(base, &self.user, &self.key, self.headers.clone());
        s.set_token(self.token());
        s
    }

    pub fn token(&self) -> Option<String> {
        crate::sync::read(&self.token).clone()
    }

    fn set_token(&self, token: Option<String>) {
        *crate::sync::write(&self.token) = token;
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    /// Log in with a password; on success the session holds the new token.
    pub fn login(&self, password: &str) -> Result<(), BoxError> {
        let mut req = self.agent.post(&self.url("/api/login"));
        for (k, v) in &self.headers {
            req = req.header(k, v);
        }
        let resp = req.send_json(serde_json::json!({ "user": self.user, "password": password }))?;
        match resp.status().as_u16() {
            200 => {}
            401 | 400 => return Err(Unauthorized.into()),
            s => return Err(format!("login failed with HTTP {s}").into()),
        }
        let cookies = resp
            .headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|v| v.to_str().ok());
        match token_from_cookies(cookies) {
            Some(t) => {
                self.set_token(Some(t));
                Ok(())
            }
            None => Err("Frigate's login returned no session token".into()),
        }
    }

    /// After a 401 made with `stale`: log in again with the saved password,
    /// unless another thread already did. True if there is a new token.
    fn renew(&self, stale: Option<&str>) -> bool {
        let _guard = crate::sync::lock(&self.login_lock);
        if self.token().as_deref() != stale {
            return true;
        }
        match saved_password(&self.key, &self.user) {
            Some(pw) => self.login(&pw).is_ok(),
            None => false,
        }
    }

    /// Send a request, logging in again once if the token was refused.
    /// `path` includes any query string. Non-2xx statuses are returned, not
    /// raised; a 401 that survives the retry is returned as is.
    pub fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        headers: &[(&str, &str)],
    ) -> Result<http::Response<ureq::Body>, BoxError> {
        self.send_waiting(method, path, body, headers, None)
    }

    /// `send`, waiting up to `wait` for the answer to start rather than the
    /// usual 30 seconds: Frigate's generative AI can think for minutes.
    pub fn send_waiting(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        headers: &[(&str, &str)],
        wait: Option<Duration>,
    ) -> Result<http::Response<ureq::Body>, BoxError> {
        self.send_timed(method, path, body, headers, wait, None)
    }

    /// `send_waiting`, and the whole body within `whole`, so a server that
    /// goes quiet halfway doesn't hold a thread for ever.
    pub fn send_within(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        headers: &[(&str, &str)],
        wait: Duration,
        whole: Duration,
    ) -> Result<http::Response<ureq::Body>, BoxError> {
        self.send_timed(method, path, body, headers, Some(wait), Some(whole))
    }

    fn send_timed(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        headers: &[(&str, &str)],
        wait: Option<Duration>,
        whole: Option<Duration>,
    ) -> Result<http::Response<ureq::Body>, BoxError> {
        let run = |req: http::Request<Vec<u8>>| -> Result<http::Response<ureq::Body>, ureq::Error> {
            match wait {
                Some(w) => self.agent.run(
                    self.agent
                        .configure_request(req)
                        .timeout_recv_response(Some(w))
                        .timeout_recv_body(whole)
                        .build(),
                ),
                None => self.agent.run(req),
            }
        };
        let mut retried = false;
        loop {
            let token = self.token();
            let mut req = http::Request::builder().method(method).uri(self.url(path));
            if let Some(t) = &token {
                req = req.header("authorization", format!("Bearer {t}"));
            }
            for (k, v) in &self.headers {
                req = req.header(k, v);
            }
            for (k, v) in headers {
                req = req.header(*k, *v);
            }
            // JSON unless the caller says otherwise (an upload's form).
            let typed = headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("content-type"));
            let resp = match body {
                Some(b) if typed => run(req.body(b.to_vec())?)?,
                Some(b) => run(req
                    .header("content-type", "application/json")
                    .body(b.to_vec())?)?,
                None => run(req.body(Vec::new())?)?,
            };
            if resp.status() == 401 && !retried && self.renew(token.as_deref()) {
                retried = true;
                continue;
            }
            return Ok(resp);
        }
    }

    /// GET `path` and save the body to `dest`, atomically.
    pub fn download(&self, path: &str, dest: &std::path::Path) -> Result<(), BoxError> {
        self.download_telling(path, dest, &mut |_, _| ())
    }

    /// `download`, telling `progress` the bytes so far and, if Frigate said,
    /// how many there are.
    pub fn download_telling(
        &self,
        path: &str,
        dest: &std::path::Path,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<(), BoxError> {
        let resp = self.send("GET", path, None, &[])?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status().as_u16()).into());
        }
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = dest.with_extension("part");
        let mut file = std::fs::File::create(&tmp)?;
        let mut body = resp.into_body();
        let total = body.content_length();
        let mut reader = body.with_config().limit(u64::MAX).reader();
        let mut done = 0;
        loop {
            // A megabyte at a time.
            let n = std::io::copy(&mut reader.by_ref().take(1 << 20), &mut file)?;
            if n == 0 {
                break;
            }
            done += n;
            progress(done, total);
        }
        std::fs::rename(tmp, dest)?;
        Ok(())
    }

    /// Open a WebSocket on this server (e.g. `/ws`), with the token and the
    /// same one-time re-login on a refused handshake.
    pub fn websocket(&self, path: &str) -> Result<Socket, BoxError> {
        use tungstenite::client::IntoClientRequest;
        let mut retried = false;
        loop {
            let token = self.token();
            let ws_url = format!("{}{}", self.base.replacen("http", "ws", 1), path);
            let uri: http::Uri = ws_url.parse()?;
            let host = uri.host().ok_or("no host")?.to_owned();
            let tls = uri.scheme_str() == Some("wss");
            let port = uri.port_u16().unwrap_or(if tls { 443 } else { 80 });
            let mut request = ws_url.as_str().into_client_request()?;
            if let Some(t) = &token {
                request
                    .headers_mut()
                    .insert("authorization", format!("Bearer {t}").parse()?);
            }
            for (k, v) in &self.headers {
                request.headers_mut().insert(
                    http::HeaderName::from_bytes(k.as_bytes())?,
                    http::HeaderValue::from_str(v)?,
                );
            }
            let tcp = connect_any(&host, port)?;
            tcp.set_read_timeout(Some(Duration::from_secs(30)))?;
            let connector = if tls {
                Some(tungstenite::Connector::NativeTls(tls_connector()?))
            } else {
                None
            };
            match tungstenite::client_tls_with_config(request, tcp, None, connector) {
                Ok((ws, _)) => return Ok(ws),
                Err(tungstenite::HandshakeError::Failure(tungstenite::Error::Http(resp)))
                    if resp.status() == 401 && !retried && self.renew(token.as_deref()) =>
                {
                    retried = true;
                }
                Err(e) => return Err(e.to_string().into()),
            }
        }
    }
}

/// The TCP connection under a WebSocket.
pub fn tcp(ws: &Socket) -> Option<&std::net::TcpStream> {
    use tungstenite::stream::MaybeTlsStream;
    match ws.get_ref() {
        MaybeTlsStream::NativeTls(s) => Some(s.get_ref()),
        MaybeTlsStream::Plain(s) => Some(s),
        _ => None,
    }
}

/// Connect to the first of `host`'s addresses that answers, in the
/// resolver's order (as HTTP requests do): a name with an IPv6 and an IPv4
/// address still works when one of them does not.
fn connect_any(host: &str, port: u16) -> Result<std::net::TcpStream, BoxError> {
    let addrs: Vec<_> = std::net::ToSocketAddrs::to_socket_addrs(&(host, port))?.collect();
    let wait = if addrs.len() > 1 {
        Duration::from_secs(5)
    } else {
        Duration::from_secs(10)
    };
    let mut last = None;
    for addr in &addrs {
        match std::net::TcpStream::connect_timeout(addr, wait) {
            Ok(tcp) => return Ok(tcp),
            Err(e) => last = Some(e),
        }
    }
    Err(last.map_or_else(|| "could not resolve the server".into(), Into::into))
}

#[derive(Debug)]
pub struct Unauthorized;
impl std::fmt::Display for Unauthorized {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("wrong username or password")
    }
}
impl std::error::Error for Unauthorized {}

fn keyring_entry(base: &str, user: &str) -> Option<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, &format!("{user}@{}", origin(base))).ok()
}

pub fn saved_password(base: &str, user: &str) -> Option<String> {
    if user.is_empty() {
        return None;
    }
    keyring_entry(base, user)?.get_password().ok()
}

pub fn save_password(base: &str, user: &str, password: &str) -> Result<(), BoxError> {
    keyring_entry(base, user)
        .ok_or("no secret store")?
        .set_password(password)
        .map_err(Into::into)
}

pub fn forget_password(base: &str, user: &str) {
    if let Some(e) = keyring_entry(base, user) {
        let _ = e.delete_credential();
    }
}

/// A server's custom headers live in the secret store as one entry,
/// `Name: value` a line, under the server's id.
fn headers_entry(id: &str) -> Option<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, &format!("headers@{id}")).ok()
}

pub fn saved_headers(id: &str) -> String {
    headers_entry(id)
        .and_then(|e| e.get_password().ok())
        .unwrap_or_default()
}

/// Save a server's headers; empty `text` deletes them.
pub fn save_headers(id: &str, text: &str) -> Result<(), BoxError> {
    let entry = headers_entry(id).ok_or("no secret store")?;
    if text.is_empty() {
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.into()),
        }
    } else {
        entry.set_password(text).map_err(Into::into)
    }
}

/// The session token from a login's Set-Cookie headers: Frigate's cookie
/// is `frigate_token` unless its config renames it, so prefer that name and
/// fall back to any cookie whose name ends in `token`.
fn token_from_cookies<'a>(cookies: impl Iterator<Item = &'a str>) -> Option<String> {
    let pairs: Vec<(String, String)> = cookies
        .filter_map(|c| {
            let (name, value) = c.split(';').next()?.split_once('=')?;
            Some((name.trim().to_owned(), value.trim().to_owned()))
        })
        .filter(|(_, v)| !v.is_empty())
        .collect();
    pairs
        .iter()
        .find(|(n, _)| n == "frigate_token")
        .or_else(|| pairs.iter().find(|(n, _)| n.ends_with("token")))
        .map(|(_, v)| v.clone())
}

/// Scheme, host and port alone.
pub fn origin(base: &str) -> String {
    let base = normalize_base(base);
    match base.split_once("://") {
        Some((scheme, rest)) => format!("{scheme}://{}", rest.split('/').next().unwrap_or(rest)),
        None => base,
    }
}

/// Trim whitespace and trailing slashes, and default to http:// when no scheme is given.
pub fn normalize_base(base: &str) -> String {
    let base = base.trim().trim_end_matches('/');
    if base.contains("://") {
        base.to_owned()
    } else {
        format!("http://{base}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_base() {
        assert_eq!(
            normalize_base(" frigate.lan:5000/ "),
            "http://frigate.lan:5000"
        );
        assert_eq!(
            normalize_base("https://nvr.example/"),
            "https://nvr.example"
        );
    }

    #[test]
    fn finds_token_cookie() {
        let cookies = [
            "other=1; Path=/",
            "frigate_token=eyJabc.def; Path=/; HttpOnly; Secure",
        ];
        assert_eq!(
            token_from_cookies(cookies.into_iter()).as_deref(),
            Some("eyJabc.def")
        );
        let renamed = ["my_token=xyz; Path=/"];
        assert_eq!(
            token_from_cookies(renamed.into_iter()).as_deref(),
            Some("xyz")
        );
        assert_eq!(token_from_cookies(["a=b"].into_iter()), None);
    }

    /// A server that answers 200 only with `X-Token: abc`, and 403
    /// otherwise, as a proxy wanting an access token does; and a port
    /// with nothing on it.
    fn guarded() -> (String, std::thread::JoinHandle<()>) {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let handle = std::thread::spawn(move || {
            for _ in 0..4 {
                let Ok(req) = server.recv() else { return };
                let ok = req
                    .headers()
                    .iter()
                    .any(|h| h.field.equiv("x-token") && h.value.as_str() == "abc");
                let _ = req.respond(tiny_http::Response::empty(if ok { 200 } else { 403 }));
            }
        });
        (format!("http://127.0.0.1:{port}"), handle)
    }

    #[test]
    fn sends_custom_headers() {
        let (base, server) = guarded();
        let token = vec![("X-Token".to_owned(), "abc".to_owned())];
        let with = Session::new(&base, "", &base, token.clone());
        let without = Session::new(&base, "", &base, Vec::new());
        assert_eq!(
            with.send("GET", "/api/config", None, &[]).unwrap().status(),
            200
        );
        assert_eq!(
            without
                .send("GET", "/api/config", None, &[])
                .unwrap()
                .status(),
            403
        );
        // Moving to another address keeps them.
        let moved = with.moved(&base);
        assert_eq!(
            moved
                .send("GET", "/api/version", None, &[])
                .unwrap()
                .status(),
            200
        );
        // Any answer counts as answering, even a refusal.
        assert!(answers(&base, &[], Duration::from_secs(5)));
        server.join().unwrap();
    }

    /// Frigate on its authenticated port: a login hands out a token as a
    /// cookie, and a WebSocket opens only with it (401 otherwise).
    fn signed_in_only() -> (String, std::thread::JoinHandle<()>) {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let handle = std::thread::spawn(move || {
            for _ in 0..3 {
                let Ok(req) = server.recv() else { return };
                if req.url() == "/api/login" {
                    let cookie =
                        tiny_http::Header::from_bytes("Set-Cookie", "frigate_token=tok; Path=/")
                            .unwrap();
                    let _ = req.respond(tiny_http::Response::empty(200).with_header(cookie));
                    continue;
                }
                let header = |name: &'static str| -> String {
                    req.headers()
                        .iter()
                        .find(|h| h.field.equiv(name))
                        .map(|h| h.value.as_str().to_owned())
                        .unwrap_or_default()
                };
                let (bearer, key) = (header("authorization"), header("sec-websocket-key"));
                if bearer != "Bearer tok" {
                    let _ = req.respond(tiny_http::Response::empty(401));
                    continue;
                }
                let accept = tungstenite::handshake::derive_accept_key(key.as_bytes());
                let response = tiny_http::Response::empty(101)
                    .with_header(tiny_http::Header::from_bytes("Upgrade", "websocket").unwrap())
                    .with_header(tiny_http::Header::from_bytes("Connection", "Upgrade").unwrap())
                    .with_header(
                        tiny_http::Header::from_bytes("Sec-WebSocket-Accept", accept).unwrap(),
                    );
                let mut stream = req.upgrade("websocket", response);
                let _ = stream.flush();
            }
        });
        (format!("http://127.0.0.1:{port}"), handle)
    }

    #[test]
    fn a_websocket_opens_with_the_session_token() {
        let (base, server) = signed_in_only();
        let session = Session::new(&base, "user", &base, Vec::new());
        // Before logging in, refused: the reason says so.
        let refused = session.websocket("/live/mse/api/ws?src=front").unwrap_err();
        assert!(refused.to_string().contains("401"), "{refused}");
        // The stand-in takes any password: one made up for the run.
        let password = format!("{:x}", std::process::id());
        session.login(&password).unwrap();
        assert!(session.websocket("/live/mse/api/ws?src=front").is_ok());
        server.join().unwrap();
    }

    #[test]
    fn nothing_answers_on_a_closed_port() {
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", closed.local_addr().unwrap());
        drop(closed);
        assert!(!answers(&base, &[], Duration::from_secs(2)));
    }

    #[test]
    fn origin_strips_path() {
        assert_eq!(origin("https://frigate.lan/sub/"), "https://frigate.lan");
        assert_eq!(origin("frigate.lan:5000"), "http://frigate.lan:5000");
    }
}
