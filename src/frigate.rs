//! A small blocking client for the Frigate HTTP API.
//!
//! Calls here block, so the QObject layer runs them on a background thread
//! and queues the result back to the Qt thread.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::time::Duration;

#[derive(Debug, Deserialize)]
pub struct Config {
    pub cameras: BTreeMap<String, CameraConfig>,
}

#[derive(Debug, Deserialize)]
pub struct CameraConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct Event {
    pub id: String,
    pub camera: String,
    pub label: String,
    pub start_time: f64,
    pub end_time: Option<f64>,
    #[serde(default)]
    pub has_clip: bool,
    #[serde(default)]
    pub has_snapshot: bool,
}

pub struct Client {
    base: String,
    agent: ureq::Agent,
    token: Option<String>,
}

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Whether an error means Frigate wants a (new) login.
pub fn is_unauthorized(e: &BoxError) -> bool {
    matches!(
        e.downcast_ref::<ureq::Error>(),
        Some(ureq::Error::StatusCode(401))
    )
}

impl Client {
    /// `base` is the Frigate address, e.g. `http://frigate.local:5000`.
    pub fn new(base: &str) -> Self {
        // Trust the system certificate store, so a homelab CA works.
        let tls = ureq::tls::TlsConfig::builder()
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into();
        Self {
            base: normalize_base(base),
            agent,
            token: None,
        }
    }

    pub fn with_token(mut self, token: Option<String>) -> Self {
        self.token = token.filter(|t| !t.is_empty());
        self
    }

    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    fn get(&self, path: &str) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        let req = self.agent.get(&self.url(path));
        match &self.token {
            Some(t) => req.header("Authorization", format!("Bearer {t}")),
            None => req,
        }
    }

    /// Log in on Frigate's authenticated port and keep the session token.
    pub fn login(&mut self, user: &str, password: &str) -> Result<(), BoxError> {
        let resp = self
            .agent
            .post(&self.url("/api/login"))
            .send_json(serde_json::json!({ "user": user, "password": password }))?;
        let cookies = resp
            .headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|v| v.to_str().ok());
        self.token = token_from_cookies(cookies);
        match self.token {
            Some(_) => Ok(()),
            None => Err("Frigate's login returned no session token".into()),
        }
    }

    pub fn version(&self) -> Result<String, ureq::Error> {
        let mut resp = self.get("/api/version").call()?;
        Ok(resp.body_mut().read_to_string()?.trim().to_owned())
    }

    pub fn config(&self) -> Result<Config, ureq::Error> {
        self.get("/api/config").call()?.body_mut().read_json()
    }

    /// Save an event's clip to `dest`.
    pub fn download_clip(&self, id: &str, dest: &std::path::Path) -> Result<(), BoxError> {
        let mut resp = self.get(&format!("/api/events/{id}/clip.mp4")).call()?;
        let tmp = dest.with_extension("part");
        let mut file = std::fs::File::create(&tmp)?;
        std::io::copy(
            &mut resp.body_mut().with_config().limit(u64::MAX).reader(),
            &mut file,
        )?;
        std::fs::rename(tmp, dest)?;
        Ok(())
    }

    /// Most recent events, newest first; `camera` of `None` means all cameras.
    pub fn events(&self, camera: Option<&str>, limit: u32) -> Result<Vec<Event>, ureq::Error> {
        let mut req = self.get("/api/events").query("limit", limit.to_string());
        if let Some(camera) = camera {
            req = req.query("cameras", camera);
        }
        req.call()?.body_mut().read_json()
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

/// Scheme, host and port alone: what the QML image loader matches against.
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

pub fn snapshot_url(base: &str, camera: &str, height: u32) -> String {
    format!(
        "{}/api/{camera}/latest.jpg?h={height}",
        normalize_base(base)
    )
}

pub fn event_thumbnail_url(base: &str, id: &str) -> String {
    format!("{}/api/events/{id}/thumbnail.jpg", normalize_base(base))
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

    #[test]
    fn parses_config_cameras() {
        let cfg: Config = serde_json::from_str(
            r#"{"cameras":{"front":{"enabled":true},"yard":{"enabled":false},"side":{}}}"#,
        )
        .unwrap();
        let names: Vec<_> = cfg.cameras.keys().cloned().collect();
        assert_eq!(names, ["front", "side", "yard"]);
        assert!(!cfg.cameras["yard"].enabled);
        assert!(cfg.cameras["side"].enabled);
    }

    #[test]
    fn parses_events() {
        let events: Vec<Event> = serde_json::from_str(
            r#"[{"id":"1.2-abc","camera":"front","label":"person","start_time":1.5,
                 "end_time":null,"has_clip":true,"has_snapshot":true,"extra":1}]"#,
        )
        .unwrap();
        assert_eq!(events[0].label, "person");
        assert!(events[0].end_time.is_none());
    }
}
