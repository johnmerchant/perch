use crate::session;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "local")]
    pub home_address: String,
    #[serde(default, rename = "remote", skip_serializing_if = "String::is_empty")]
    pub away_address: String,
    #[serde(default)]
    pub user: String,
    #[serde(default, rename = "headers", skip_serializing_if = "Vec::is_empty")]
    pub header_names: Vec<String>,
}

impl Server {
    pub fn title(&self) -> String {
        if self.name.trim().is_empty() {
            host(&self.home_address)
        } else {
            self.name.trim().to_owned()
        }
    }

    pub fn addresses(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for a in [&self.home_address, &self.away_address] {
            if a.trim().is_empty() {
                continue;
            }
            let a = session::normalize_base(a);
            if !out.contains(&a) {
                out.push(a);
            }
        }
        out
    }

    pub fn password_key(&self) -> String {
        session::normalize_base(&self.home_address)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Servers {
    #[serde(default)]
    pub active: String,
    #[serde(default)]
    pub servers: Vec<Server>,
}

impl Servers {
    pub fn parse(text: &str) -> Self {
        let mut s: Self = serde_json::from_str(text).unwrap_or_default();
        s.servers
            .retain(|x| !x.id.is_empty() && !x.home_address.trim().is_empty());
        s.fix_active();
        s
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn get(&self, id: &str) -> Option<&Server> {
        self.servers.iter().find(|s| s.id == id)
    }

    pub fn active(&self) -> Option<&Server> {
        self.get(&self.active)
    }

    fn fix_active(&mut self) {
        if self.get(&self.active).is_none() {
            self.active = self
                .servers
                .first()
                .map(|s| s.id.clone())
                .unwrap_or_default();
        }
    }

    pub fn migrate(&mut self, list_ever_saved: bool, url: &str, user: &str, id: String) -> bool {
        if list_ever_saved || !self.servers.is_empty() || url.trim().is_empty() {
            return false;
        }
        self.servers.push(Server {
            id: id.clone(),
            name: String::new(),
            home_address: session::normalize_base(url),
            away_address: String::new(),
            user: user.trim().to_owned(),
            header_names: Vec::new(),
        });
        self.active = id;
        true
    }

    pub fn put(&mut self, server: Server) {
        match self.servers.iter_mut().find(|s| s.id == server.id) {
            Some(s) => *s = server,
            None => self.servers.push(server),
        }
        self.fix_active();
    }

    pub fn remove(&mut self, id: &str) -> Option<Server> {
        let at = self.servers.iter().position(|s| s.id == id)?;
        let gone = self.servers.remove(at);
        self.fix_active();
        Some(gone)
    }
}

fn file() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(config.join("perch").join("servers.json"))
}

pub fn load() -> (Servers, bool) {
    match file().and_then(|f| std::fs::read_to_string(f).ok()) {
        Some(text) => (Servers::parse(&text), true),
        None => (Servers::default(), false),
    }
}

pub fn save(servers: &Servers) -> Result<(), session::BoxError> {
    let f = file().ok_or("no configuration folder")?;
    if let Some(dir) = f.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = f.with_extension("json.part");
    std::fs::write(&tmp, servers.to_json())?;
    std::fs::rename(tmp, f)?;
    Ok(())
}

pub fn new_id() -> String {
    let mut bytes = [0u8; 8];
    if getrandom::fill(&mut bytes).is_err() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        bytes = u64::try_from(nanos & u128::from(u64::MAX))
            .unwrap_or_default()
            .to_le_bytes();
    }
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

pub fn host(base: &str) -> String {
    let origin = session::origin(base);
    origin
        .split_once("://")
        .map_or(origin.clone(), |(_, h)| h.to_owned())
}

const HEADERS_PERCH_SETS: [&str; 8] = [
    "authorization",
    "connection",
    "content-length",
    "content-type",
    "host",
    "range",
    "transfer-encoding",
    "upgrade",
];

pub fn parse_headers(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(format!("Header line {} needs a colon: Name: value", n + 1));
        };
        let (name, value) = (name.trim(), value.trim());
        let token = |c: char| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c);
        if name.is_empty() || !name.chars().all(token) {
            return Err(format!("Header line {} has no valid name.", n + 1));
        }
        if value.is_empty() || value.chars().any(char::is_control) {
            return Err(format!("The header {name} has no valid value."));
        }
        let lower = name.to_ascii_lowercase();
        if HEADERS_PERCH_SETS.contains(&lower.as_str()) {
            return Err(format!("Perch sets the {name} header itself."));
        }
        if out.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) {
            return Err(format!("The header {name} is there twice."));
        }
        out.push((name.to_owned(), value.to_owned()));
    }
    Ok(out)
}

pub fn headers_text(headers: &[(String, String)]) -> String {
    headers
        .iter()
        .map(|(n, v)| format!("{n}: {v}"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn choose(addresses: &[String], mut answers: impl FnMut(usize, &str) -> bool) -> usize {
    if addresses.len() < 2 {
        return 0;
    }
    addresses
        .iter()
        .enumerate()
        .find(|(i, a)| answers(*i, a))
        .map_or(0, |(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(id: &str, local: &str, remote: &str) -> Server {
        Server {
            id: id.into(),
            home_address: local.into(),
            away_address: remote.into(),
            ..Server::default()
        }
    }

    #[test]
    fn migrates_the_old_setting_once() {
        let mut s = Servers::default();
        assert!(s.migrate(false, " frigate.lan:8971/ ", "admin", "a1".into()));
        assert_eq!(s.active, "a1");
        assert_eq!(s.servers[0].home_address, "http://frigate.lan:8971");
        assert_eq!(s.servers[0].user, "admin");
        assert_eq!(s.servers[0].password_key(), "http://frigate.lan:8971");
        assert!(
            !s.migrate(false, "other", "", "a2".into()),
            "not over a list"
        );
        assert!(!Servers::default().migrate(false, "  ", "", "a4".into()));
    }

    #[test]
    fn removing_every_server_does_not_bring_back_the_old_setting() {
        let mut emptied = Servers::default();
        let list_ever_saved = true;
        assert!(!emptied.migrate(list_ever_saved, "frigate.lan", "", "a3".into()));
    }

    #[test]
    fn a_saved_list_reads_by_its_original_field_names() {
        let saved = r#"{"active":"a","servers":[{"id":"a","name":"","local":"http://h",
            "remote":"https://away","user":"admin","headers":["X-Token"]}]}"#;
        let list = Servers::parse(saved);
        assert_eq!(list.servers[0].home_address, "http://h");
        assert_eq!(list.servers[0].away_address, "https://away");
        assert_eq!(list.servers[0].header_names, ["X-Token"]);
        let json = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap();
        assert_eq!(json(&list.to_json()), json(saved));
    }

    #[test]
    fn round_trips_and_drops_broken_entries() {
        let mut s = Servers::default();
        s.put(server("a", "http://h1", "https://away.example"));
        s.put(server("b", "http://h2", ""));
        let back = Servers::parse(&s.to_json());
        assert_eq!(back, s);
        assert_eq!(back.active, "a");
        let broken = r#"{"active":"x","servers":[{"id":"","local":"h"},{"id":"y","local":""},{"id":"z","local":"h3"}]}"#;
        let p = Servers::parse(broken);
        assert_eq!(p.servers.len(), 1);
        assert_eq!(p.active, "z");
        assert_eq!(Servers::parse("not json"), Servers::default());
    }

    #[test]
    fn put_replaces_and_remove_moves_active() {
        let mut s = Servers::default();
        s.put(server("a", "h1", ""));
        s.put(server("b", "h2", ""));
        s.put(Server {
            name: "Cabin".into(),
            ..server("b", "h2", "")
        });
        assert_eq!(s.servers.len(), 2);
        assert_eq!(s.get("b").map(Server::title).as_deref(), Some("Cabin"));
        assert_eq!(s.get("a").map(Server::title).as_deref(), Some("h1"));
        s.active = "a".into();
        assert!(s.remove("a").is_some());
        assert_eq!(s.active, "b");
        assert!(s.remove("nope").is_none());
        s.remove("b");
        assert_eq!(s.active, "");
    }

    #[test]
    fn addresses_home_first_without_repeats() {
        let s = server("a", "192.168.1.5:5000", "https://nvr.example/");
        assert_eq!(
            s.addresses(),
            ["http://192.168.1.5:5000", "https://nvr.example"]
        );
        assert_eq!(server("a", "http://h/", "h").addresses(), ["http://h"]);
        assert_eq!(server("a", "h", " ").addresses(), ["http://h"]);
    }

    #[test]
    fn chooses_the_first_that_answers_else_home() {
        let both = ["http://home".to_owned(), "https://away".to_owned()];
        let mut tried = Vec::new();
        assert_eq!(
            choose(&both, |i, _| {
                tried.push(i);
                true
            }),
            0
        );
        assert_eq!(tried, [0], "home answered: away isn't tried");
        assert_eq!(choose(&both, |_, a| a == "https://away"), 1);
        assert_eq!(choose(&both, |_, _| false), 0, "neither: home's error");
        let only_home = &both[..1];
        assert_eq!(choose(only_home, |_, _| unreachable!("not tried")), 0);
    }

    #[test]
    fn parses_headers() {
        let h = parse_headers(
            "CF-Access-Client-Id: abc.access\n\n  CF-Access-Client-Secret:s3:cr3t \n",
        )
        .unwrap();
        assert_eq!(
            h,
            [
                ("CF-Access-Client-Id".to_owned(), "abc.access".to_owned()),
                ("CF-Access-Client-Secret".to_owned(), "s3:cr3t".to_owned())
            ]
        );
        assert_eq!(parse_headers(&headers_text(&h)).unwrap(), h);
        assert_eq!(parse_headers("").unwrap(), []);
        for bad in [
            "no colon",
            ": value",
            "Bad Name: v",
            "X-Empty:",
            "Authorization: Basic x",
            "host: h",
            "X-A: 1\nx-a: 2",
        ] {
            assert!(parse_headers(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn header_errors_never_show_values() {
        let e = parse_headers("X-Token: se\u{7}cret").unwrap_err();
        assert!(!e.contains("se"), "{e}");
    }

    #[test]
    fn host_of_address() {
        assert_eq!(host("https://nvr.example/x"), "nvr.example");
        assert_eq!(host("192.168.1.5:5000"), "192.168.1.5:5000");
    }

    #[test]
    fn ids_are_hex() {
        let id = new_id();
        assert_eq!(id.len(), 16);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(new_id(), id);
    }
}
