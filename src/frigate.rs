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
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    pub fn version(&self) -> Result<String, ureq::Error> {
        let mut resp = self.agent.get(&self.url("/api/version")).call()?;
        Ok(resp.body_mut().read_to_string()?.trim().to_owned())
    }

    pub fn config(&self) -> Result<Config, ureq::Error> {
        let mut resp = self.agent.get(&self.url("/api/config")).call()?;
        resp.body_mut().read_json()
    }

    /// Most recent events, newest first; `camera` of `None` means all cameras.
    pub fn events(&self, camera: Option<&str>, limit: u32) -> Result<Vec<Event>, ureq::Error> {
        let mut req = self
            .agent
            .get(&self.url("/api/events"))
            .query("limit", limit.to_string());
        if let Some(camera) = camera {
            req = req.query("cameras", camera);
        }
        req.call()?.body_mut().read_json()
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

pub fn event_clip_url(base: &str, id: &str) -> String {
    format!("{}/api/events/{id}/clip.mp4", normalize_base(base))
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
