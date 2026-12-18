//! The connection to one Frigate server: its address, the login token, and
//! an authenticated way to send any request. Everything that talks to
//! Frigate (QML requests, the media proxy, the event socket) goes through
//! the current session, so a token that expires is renewed in one place.

use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use ureq::http;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

const KEYRING_SERVICE: &str = "perch";

pub struct Session {
    /// e.g. `https://frigate.example`, without a trailing slash.
    pub base: String,
    pub user: String,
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
/// certificates (so a homelab CA works); ureq is set up the same way.
fn tls_connector() -> Result<native_tls::TlsConnector, native_tls::Error> {
    native_tls::TlsConnector::new()
}

impl Session {
    pub fn new(base: &str, user: &str) -> Arc<Self> {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .build()
            .into();
        Arc::new(Self {
            base: normalize_base(base),
            user: user.to_owned(),
            token: RwLock::new(None),
            login_lock: Mutex::new(()),
            agent,
        })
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
        let resp = self
            .agent
            .post(&self.url("/api/login"))
            .send_json(serde_json::json!({ "user": self.user, "password": password }))?;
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
        match saved_password(&self.base, &self.user) {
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
        let run = |req: http::Request<Vec<u8>>| -> Result<http::Response<ureq::Body>, ureq::Error> {
            match wait {
                Some(w) => self.agent.run(
                    self.agent
                        .configure_request(req)
                        .timeout_recv_response(Some(w))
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
            for (k, v) in headers {
                req = req.header(*k, *v);
            }
            let resp = match body {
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
        std::io::copy(&mut body.with_config().limit(u64::MAX).reader(), &mut file)?;
        std::fs::rename(tmp, dest)?;
        Ok(())
    }

    /// Open a WebSocket on this server (e.g. `/ws`), with the token and the
    /// same one-time re-login on a refused handshake.
    pub fn websocket(
        &self,
        path: &str,
    ) -> Result<
        tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>,
        BoxError,
    > {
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
            let addr = std::net::ToSocketAddrs::to_socket_addrs(&(host.as_str(), port))?
                .next()
                .ok_or("could not resolve the server")?;
            let tcp = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(10))?;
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

    #[test]
    fn origin_strips_path() {
        assert_eq!(origin("https://frigate.lan/sub/"), "https://frigate.lan");
        assert_eq!(origin("frigate.lan:5000"), "http://frigate.lan:5000");
    }
}
