//! Whether a newer Perch is out: the latest release on GitHub against this
//! one. Only for a copy nothing else keeps up to date; a package from a
//! distribution, Flatpak, Snap or Nix is that system's to update.

use crate::session::BoxError;
use std::path::Path;
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/johnmerchant/perch/releases/latest";
const RELEASES: &str = "https://github.com/johnmerchant/perch/releases/tag/v";

/// Where packages put programs. `/usr/local` is the user's own.
const PACKAGED: [&str; 5] = ["/usr", "/app", "/snap", "/nix/store", "/gnu/store"];

fn packaged_at(exe: &Path) -> bool {
    !exe.starts_with("/usr/local") && PACKAGED.iter().any(|dir| exe.starts_with(dir))
}

/// Whether this copy came in a package.
pub fn packaged() -> bool {
    ["FLATPAK_ID", "SNAP"]
        .iter()
        .any(|name| std::env::var_os(name).is_some())
        || std::env::current_exe().is_ok_and(|exe| packaged_at(&exe))
}

/// Where to ask, if this copy should. `PERCH_UPDATE_URL` is for tests, whose
/// copies (`PERCH_INSTANCE`) otherwise leave GitHub alone.
pub fn source() -> Option<String> {
    if let Ok(url) = std::env::var("PERCH_UPDATE_URL") {
        return Some(url);
    }
    let test = std::env::var_os("PERCH_INSTANCE").is_some();
    (!test && !packaged()).then(|| LATEST.to_owned())
}

/// `v1.2.3` or `1.2.3`; nothing else is a release of Perch.
fn parse(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.strip_prefix('v').unwrap_or(version).split('.');
    let mut next = || parts.next()?.parse().ok();
    let parsed = [next()?, next()?, next()?];
    parts.next().is_none().then_some(parsed)
}

/// The version `tag` names, if it is newer than `current`.
fn newer(tag: &str, current: &str) -> Option<String> {
    let (latest, current) = (parse(tag)?, parse(current)?);
    (latest > current).then(|| latest.map(|n| n.to_string()).join("."))
}

/// Ask `url` for the latest release: its version if newer than this one.
pub fn check(url: &str) -> Result<Option<String>, BoxError> {
    let wait = Duration::from_secs(15);
    let mut answer = crate::session::agent(wait, wait)
        .get(url)
        .header("User-Agent", "Perch")
        .header("Accept", "application/vnd.github+json")
        .call()?;
    if !answer.status().is_success() {
        return Err(format!("HTTP {}", answer.status().as_u16()).into());
    }
    let release: serde_json::Value = answer.body_mut().read_json()?;
    let tag = release["tag_name"].as_str().ok_or("no release")?;
    Ok(newer(tag, env!("CARGO_PKG_VERSION")))
}

/// The page that says what is new in `version`.
pub fn page(version: &str) -> String {
    format!("{RELEASES}{version}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_newer_from_older() {
        assert_eq!(newer("v0.3.10", "0.3.9").as_deref(), Some("0.3.10"));
        assert_eq!(newer("1.0.0", "0.9.9").as_deref(), Some("1.0.0"));
        assert_eq!(newer("v0.3.2", "0.3.2"), None);
        assert_eq!(newer("v0.3.1", "0.3.2"), None);
        for odd in ["", "v1", "v1.2", "v1.2.3.4", "v1.2.3-rc1", "nightly"] {
            assert_eq!(newer(odd, "0.3.2"), None, "{odd}");
        }
        assert!(parse(env!("CARGO_PKG_VERSION")).is_some());
    }

    #[test]
    fn packages_are_left_to_their_system() {
        for exe in [
            "/usr/bin/perch",
            "/app/bin/perch",
            "/snap/perch/12/usr/bin/perch",
            "/nix/store/abc-perch-0.3.2/bin/.perch-wrapped",
        ] {
            assert!(packaged_at(Path::new(exe)), "{exe}");
        }
        for exe in [
            "/usr/local/bin/perch",
            "/home/me/.local/bin/perch",
            "/opt/perch/perch",
            "/home/me/perch/target/debug/perch",
        ] {
            assert!(!packaged_at(Path::new(exe)), "{exe}");
        }
    }
}
