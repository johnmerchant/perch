use crate::session::BoxError;
use std::path::Path;
use std::time::Duration;

const LATEST_ON_GITHUB: &str = "https://api.github.com/repos/johnmerchant/perch/releases/latest";
const RELEASES: &str = "https://github.com/johnmerchant/perch/releases/tag/v";

const USERS_OWN_PROGRAMS: Option<&str> = users_own_programs(cfg!(target_os = "freebsd"));
const PACKAGED_PROGRAMS: [&str; 5] = ["/usr", "/app", "/snap", "/nix/store", "/gnu/store"];

const fn users_own_programs(packages_go_in_usr_local: bool) -> Option<&'static str> {
    if packages_go_in_usr_local {
        None
    } else {
        Some("/usr/local")
    }
}

fn packaged_at(exe: &Path, users_own: Option<&str>) -> bool {
    !users_own.is_some_and(|dir| exe.starts_with(dir))
        && PACKAGED_PROGRAMS.iter().any(|dir| exe.starts_with(dir))
}

pub fn packaged() -> bool {
    ["FLATPAK_ID", "SNAP"]
        .iter()
        .any(|name| std::env::var_os(name).is_some())
        || std::env::current_exe().is_ok_and(|exe| packaged_at(&exe, USERS_OWN_PROGRAMS))
}

pub fn source() -> Option<String> {
    if let Ok(url_for_tests) = std::env::var("PERCH_UPDATE_URL") {
        return Some(url_for_tests);
    }
    let test_copy = std::env::var_os("PERCH_INSTANCE").is_some();
    (!test_copy && !packaged()).then(|| LATEST_ON_GITHUB.to_owned())
}

fn release_numbers(version: &str) -> Option<semver::Version> {
    crate::version::stable(version)
}

fn version_if_newer(tag: &str, current: &str) -> Option<String> {
    let (latest, current) = (release_numbers(tag)?, release_numbers(current)?);
    (latest > current).then(|| format!("{}.{}.{}", latest.major, latest.minor, latest.patch))
}

pub fn newer_release(url: &str) -> Result<Option<String>, BoxError> {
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
    Ok(version_if_newer(tag, env!("CARGO_PKG_VERSION")))
}

pub fn whats_new_page(version: &str) -> String {
    format!("{RELEASES}{version}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_newer_from_older() {
        assert_eq!(
            version_if_newer("v0.3.10", "0.3.9").as_deref(),
            Some("0.3.10")
        );
        assert_eq!(version_if_newer("1.0.0", "0.9.9").as_deref(), Some("1.0.0"));
        assert_eq!(version_if_newer("v0.3.2", "0.3.2"), None);
        assert_eq!(version_if_newer("v0.3.1", "0.3.2"), None);
        for not_a_release in ["", "v1", "v1.2", "v1.2.3.4", "v1.2.3-rc1", "nightly"] {
            assert_eq!(
                version_if_newer(not_a_release, "0.3.2"),
                None,
                "{not_a_release}"
            );
        }
        assert!(release_numbers(env!("CARGO_PKG_VERSION")).is_some());
    }

    #[test]
    fn packages_are_left_to_their_system() {
        for exe in [
            "/usr/bin/perch",
            "/app/bin/perch",
            "/snap/perch/12/usr/bin/perch",
            "/nix/store/abc-perch-0.3.2/bin/.perch-wrapped",
        ] {
            assert!(
                packaged_at(Path::new(exe), users_own_programs(false)),
                "{exe}"
            );
        }
        for exe in [
            "/usr/local/bin/perch",
            "/home/me/.local/bin/perch",
            "/opt/perch/perch",
            "/home/me/perch/target/debug/perch",
        ] {
            assert!(
                !packaged_at(Path::new(exe), users_own_programs(false)),
                "{exe}"
            );
        }
    }

    #[test]
    fn what_pkg_installs_on_freebsd_is_left_to_pkg() {
        let pkg_installs_here = users_own_programs(true);
        assert!(packaged_at(
            Path::new("/usr/local/bin/perch"),
            pkg_installs_here
        ));
        assert!(!packaged_at(
            Path::new("/home/me/.local/bin/perch"),
            pkg_installs_here
        ));
    }
}
