use std::io::Read;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use ureq::http;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

pub type Socket = tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>;

const KEYRING_SERVICE: &str = "perch";

pub const GENERATIVE_AI_WAIT: Duration = Duration::from_secs(300);
const ONE_MEGABYTE: u64 = 1 << 20;

pub struct Session {
    pub base: String,
    pub user: String,
    pub key: String,
    secret_headers: Vec<(String, String)>,
    token: RwLock<Option<String>>,
    one_login_at_a_time: Mutex<()>,
    agent: ureq::Agent,
}

static CURRENT: RwLock<Option<Arc<Session>>> = RwLock::new(None);

pub fn current() -> Option<Arc<Session>> {
    crate::sync::read(&CURRENT).clone()
}

pub fn set_current(session: Option<Arc<Session>>) {
    *crate::sync::write(&CURRENT) = session;
}

fn shared_tls_connector() -> Result<native_tls::TlsConnector, BoxError> {
    static CERTIFICATES_LOADED_ONCE: std::sync::OnceLock<Result<native_tls::TlsConnector, String>> =
        std::sync::OnceLock::new();
    CERTIFICATES_LOADED_ONCE
        .get_or_init(|| native_tls::TlsConnector::new().map_err(|e| e.to_string()))
        .clone()
        .map_err(Into::into)
}

pub fn init_tls() {
    let made_first_so_openssl_outlives_exit = shared_tls_connector();
    if let Err(e) = made_first_so_openssl_outlives_exit {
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
            secret_headers: headers,
            token: RwLock::new(None),
            one_login_at_a_time: Mutex::new(()),
            agent: agent(Duration::from_secs(10), Duration::from_secs(30)),
        })
    }

    pub fn moved(&self, base: &str) -> Arc<Self> {
        let s = Self::new(base, &self.user, &self.key, self.secret_headers.clone());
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

    pub fn login(&self, password: &str) -> Result<(), BoxError> {
        let mut req = self.agent.post(&self.url("/api/login"));
        for (k, v) in &self.secret_headers {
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

    fn renew(&self, refused_token: Option<&str>) -> bool {
        let _guard = crate::sync::lock(&self.one_login_at_a_time);
        let renewed_by_another_thread = self.token().as_deref() != refused_token;
        if renewed_by_another_thread {
            return true;
        }
        match saved_password(&self.key, &self.user) {
            Some(pw) => self.login(&pw).is_ok(),
            None => false,
        }
    }

    pub fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        headers: &[(&str, &str)],
    ) -> Result<http::Response<ureq::Body>, BoxError> {
        self.send_waiting(method, path, body, headers, None)
    }

    pub fn send_waiting(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        headers: &[(&str, &str)],
        until_answer_starts: Option<Duration>,
    ) -> Result<http::Response<ureq::Body>, BoxError> {
        self.send_timed(method, path, body, headers, until_answer_starts, None)
    }

    pub fn send_within(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        headers: &[(&str, &str)],
        until_answer_starts: Duration,
        until_body_ends: Duration,
    ) -> Result<http::Response<ureq::Body>, BoxError> {
        self.send_timed(
            method,
            path,
            body,
            headers,
            Some(until_answer_starts),
            Some(until_body_ends),
        )
    }

    fn send_timed(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        headers: &[(&str, &str)],
        until_answer_starts: Option<Duration>,
        until_body_ends: Option<Duration>,
    ) -> Result<http::Response<ureq::Body>, BoxError> {
        let run = |req: http::Request<Vec<u8>>| -> Result<http::Response<ureq::Body>, ureq::Error> {
            match until_answer_starts {
                Some(w) => self.agent.run(
                    self.agent
                        .configure_request(req)
                        .timeout_recv_response(Some(w))
                        .timeout_recv_body(until_body_ends)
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
            for (k, v) in &self.secret_headers {
                req = req.header(k, v);
            }
            for (k, v) in headers {
                req = req.header(*k, *v);
            }
            let caller_gave_content_type = headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("content-type"));
            let resp = match body {
                Some(b) if caller_gave_content_type => run(req.body(b.to_vec())?)?,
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

    pub fn download(&self, path: &str, dest: &std::path::Path) -> Result<(), BoxError> {
        self.download_telling(path, dest, &mut |_, _| ())
    }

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
        let mut file = crate::files::part_of_download(dest)?;
        let mut body = resp.into_body();
        let total = body.content_length();
        let mut reader = body.with_config().limit(u64::MAX).reader();
        let mut done = 0;
        loop {
            let n = std::io::copy(&mut reader.by_ref().take(ONE_MEGABYTE), &mut file)?;
            if n == 0 {
                break;
            }
            done += n;
            progress(done, total);
        }
        file.persist(dest).map_err(|e| e.error)?;
        Ok(())
    }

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
            for (k, v) in &self.secret_headers {
                request.headers_mut().insert(
                    http::HeaderName::from_bytes(k.as_bytes())?,
                    http::HeaderValue::from_str(v)?,
                );
            }
            let tcp = connect_to_first_that_answers(&host, port)?;
            tcp.set_read_timeout(Some(Duration::from_secs(30)))?;
            let connector = if tls {
                Some(tungstenite::Connector::NativeTls(shared_tls_connector()?))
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

pub fn tcp(ws: &Socket) -> Option<&std::net::TcpStream> {
    use tungstenite::stream::MaybeTlsStream;
    match ws.get_ref() {
        MaybeTlsStream::NativeTls(s) => Some(s.get_ref()),
        MaybeTlsStream::Plain(s) => Some(s),
        _ => None,
    }
}

fn connect_to_first_that_answers(host: &str, port: u16) -> Result<std::net::TcpStream, BoxError> {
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

fn keyring_entry(account: &str) -> Option<keyring_core::Entry> {
    let store: Arc<keyring_core::CredentialStore> =
        dbus_secret_service_keyring_store::Store::new().ok()?;
    keyring_core::Entry::new_in_store(&store, KEYRING_SERVICE, account).ok()
}

pub fn saved_password(base: &str, user: &str) -> Option<String> {
    if user.is_empty() {
        return None;
    }
    keyring_entry(&format!("{user}@{}", origin(base)))?
        .get_password()
        .ok()
}

pub fn save_password(base: &str, user: &str, password: &str) -> Result<(), BoxError> {
    keyring_entry(&format!("{user}@{}", origin(base)))
        .ok_or("no secret store")?
        .set_password(password)
        .map_err(Into::into)
}

fn origin_up_to_0_4_3(address: &str) -> String {
    let address = address.trim().trim_end_matches('/');
    let (scheme, rest) = address.split_once("://").unwrap_or(("http", address));
    format!("{scheme}://{}", rest.split('/').next().unwrap_or(rest))
}

pub fn carry_over_password_of_an_older_perch(address: &str, user: &str) {
    let old = origin_up_to_0_4_3(address);
    if user.is_empty() || old == origin(address) || saved_password(address, user).is_some() {
        return;
    }
    let Some(entry) = keyring_entry(&format!("{user}@{old}")) else {
        return;
    };
    if let Ok(password) = entry.get_password() {
        if save_password(address, user, &password).is_ok() {
            let _ = entry.delete_credential();
        }
    }
}

pub fn forget_password(base: &str, user: &str) {
    if let Some(e) = keyring_entry(&format!("{user}@{}", origin(base))) {
        let _ = e.delete_credential();
    }
}

fn headers_entry(id: &str) -> Option<keyring_core::Entry> {
    keyring_entry(&format!("headers@{id}"))
}

pub fn saved_headers(id: &str) -> String {
    headers_entry(id)
        .and_then(|e| e.get_password().ok())
        .unwrap_or_default()
}

pub fn save_headers(id: &str, text: &str) -> Result<(), BoxError> {
    let entry = headers_entry(id).ok_or("no secret store")?;
    if text.is_empty() {
        match entry.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.into()),
        }
    } else {
        entry.set_password(text).map_err(Into::into)
    }
}

fn token_from_cookies<'a>(cookies: impl Iterator<Item = &'a str>) -> Option<String> {
    let pairs: Vec<(String, String)> = cookies
        .filter_map(|c| {
            let cookie = cookie::Cookie::parse(c.trim()).ok()?;
            let name = cookie.name().trim().to_owned();
            let value = cookie.value().trim().to_owned();
            (!value.is_empty()).then_some((name, value))
        })
        .collect();
    pairs
        .iter()
        .find(|(n, _)| n == "frigate_token")
        .or_else(|| pairs.iter().find(|(n, _)| n.ends_with("token")))
        .map(|(_, v)| v.clone())
}

pub fn origin(base: &str) -> String {
    let base = normalize_base(base);
    if let Ok(url) = url::Url::parse(&base) {
        let origin = url.origin().ascii_serialization();
        if origin != "null" {
            return origin;
        }
    }
    match base.split_once("://") {
        Some((scheme, rest)) => format!("{scheme}://{}", rest.split('/').next().unwrap_or(rest)),
        None => base,
    }
}

pub fn normalize_base(base: &str) -> String {
    let base = base.trim().trim_end_matches('/');
    let candidate = if base.contains("://") {
        base.to_owned()
    } else {
        format!("http://{base}")
    };
    url::Url::parse(&candidate).map_or(candidate, |url| {
        url.as_str().trim_end_matches('/').to_owned()
    })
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
    fn prefers_the_frigate_token_cookie_else_one_ending_in_token() {
        let cookies = [
            "csrf_token=no; Path=/",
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

    fn proxy_wanting_x_token_abc(requests: usize) -> (String, std::thread::JoinHandle<()>) {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let handle = std::thread::spawn(move || {
            for _ in 0..requests {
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
    fn sends_custom_headers_also_from_another_address() {
        let (base, server) = proxy_wanting_x_token_abc(3);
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
        let moved = with.moved(&base);
        assert_eq!(
            moved
                .send("GET", "/api/version", None, &[])
                .unwrap()
                .status(),
            200
        );
        server.join().unwrap();
    }

    #[test]
    fn a_refusal_counts_as_answering() {
        let (base, server) = proxy_wanting_x_token_abc(1);
        assert!(answers(&base, &[], Duration::from_secs(5)));
        server.join().unwrap();
    }

    fn frigate_wanting_a_login() -> (String, std::thread::JoinHandle<()>) {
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
    fn a_websocket_opens_only_with_the_session_token() {
        let (base, server) = frigate_wanting_a_login();
        let session = Session::new(&base, "user", &base, Vec::new());
        let refused_before_login = session.websocket("/live/mse/api/ws?src=front").unwrap_err();
        assert!(
            refused_before_login.to_string().contains("401"),
            "{refused_before_login}"
        );
        let any_made_up_password = format!("{:x}", std::process::id());
        session.login(&any_made_up_password).unwrap();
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
    fn an_older_perch_filed_passwords_by_the_address_as_typed() {
        for (typed, then, now) in [
            (
                "https://NVR.lan:443/x/",
                "https://NVR.lan:443",
                "https://nvr.lan",
            ),
            ("frigate:80", "http://frigate:80", "http://frigate"),
            ("frigate:5000", "http://frigate:5000", "http://frigate:5000"),
        ] {
            assert_eq!(origin_up_to_0_4_3(typed), then);
            assert_eq!(origin(typed), now);
        }
    }

    #[test]
    fn origin_strips_path() {
        assert_eq!(origin("https://frigate.lan/sub/"), "https://frigate.lan");
        assert_eq!(origin("frigate.lan:5000"), "http://frigate.lan:5000");
    }
}
