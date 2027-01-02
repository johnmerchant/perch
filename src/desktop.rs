use crate::bus::Bus;
use crate::live_popup;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const PASSWORD_STORE: &str = "org.freedesktop.secrets";
const KRUNNER: &str = "org.kde.krunner";
const SYSTEM_SETTINGS_LINKS: &str = "x-scheme-handler/systemsettings";
const PLASMA_PARTS: [&str; 3] = [
    "plasma/plasmoids/dev.johnmerchant.perch.tray",
    "plasma/plasmoids/dev.johnmerchant.perch.cameras",
    "plasma/wallpapers/dev.johnmerchant.perch.wallpaper",
];

enum Services {
    Known(HashSet<String>),
    NotAllowedToAsk,
    NoBus,
}

impl Services {
    fn on(bus: Result<Bus, crate::bus::Error>) -> Self {
        let Ok(bus) = bus else { return Self::NoBus };
        match (bus.names(), bus.names_it_can_start()) {
            (Ok(running), Ok(startable)) => {
                Self::Known(running.into_iter().chain(startable).collect())
            }
            _ => Self::NotAllowedToAsk,
        }
    }

    fn may_have(&self, name: &str) -> bool {
        match self {
            Self::Known(names) => names.contains(name),
            Self::NotAllowedToAsk => true,
            Self::NoBus => false,
        }
    }
}

fn hidden_by_a_sandbox() -> bool {
    ["FLATPAK_ID", "SNAP"]
        .iter()
        .any(|name| std::env::var_os(name).is_some())
}

fn is_plasma(desktops: &str) -> bool {
    desktops.split(':').any(|d| d.eq_ignore_ascii_case("kde"))
}

pub fn plasma() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| is_plasma(&d))
}

pub fn keeps_popups_on_top() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| live_popup::keeps_on_top(&d))
}

pub fn password_store() -> bool {
    Services::on(Bus::session()).may_have(PASSWORD_STORE)
}

pub fn krunner() -> bool {
    hidden_by_a_sandbox() || Services::on(Bus::session()).may_have(KRUNNER)
}

pub fn system_settings() -> bool {
    if hidden_by_a_sandbox() {
        return plasma();
    }
    opens_system_settings(&data_folders())
}

fn data_folders() -> Vec<PathBuf> {
    use etcetera::BaseStrategy as _;
    let own = etcetera::choose_base_strategy()
        .ok()
        .map(|dirs| dirs.data_dir());
    let shared = std::env::var_os("XDG_DATA_DIRS")
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    own.into_iter()
        .chain(std::env::split_paths(&shared))
        .collect()
}

pub fn plasma_parts_overriding_the_installed() -> Vec<PathBuf> {
    if hidden_by_a_sandbox() || !plasma() {
        return Vec::new();
    }
    match data_folders().split_first() {
        Some((own, shared)) => parts_overriding(own, shared),
        None => Vec::new(),
    }
}

fn parts_overriding(own: &Path, shared: &[PathBuf]) -> Vec<PathBuf> {
    let has = |folder: &Path, part: &str| folder.join(part).join("metadata.json").is_file();
    PLASMA_PARTS
        .iter()
        .filter(|part| has(own, part))
        .filter(|part| shared.iter().any(|dir| dir != own && has(dir, part)))
        .map(|part| own.join(part))
        .collect()
}

fn opens_system_settings(data_folders: &[PathBuf]) -> bool {
    data_folders
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder.join("applications")).ok())
        .flatten()
        .flatten()
        .any(|entry| handles_system_settings(&entry.path()))
}

fn handles_system_settings(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "desktop")
        && std::fs::read_to_string(path).is_ok_and(|text| {
            text.lines()
                .filter_map(|line| line.strip_prefix("MimeType"))
                .filter_map(|rest| rest.trim_start().strip_prefix('='))
                .flat_map(|types| types.split(';'))
                .any(|kind| kind.trim() == SYSTEM_SETTINGS_LINKS)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(names: &[&str]) -> Services {
        Services::Known(names.iter().map(|&n| n.to_owned()).collect())
    }

    #[test]
    fn a_service_is_there_if_the_bus_lists_it() {
        assert!(known(&[PASSWORD_STORE]).may_have(PASSWORD_STORE));
        assert!(!known(&[KRUNNER]).may_have(PASSWORD_STORE));
    }

    #[test]
    fn nothing_is_taken_away_because_a_sandbox_forbids_asking() {
        assert!(Services::NotAllowedToAsk.may_have(PASSWORD_STORE));
    }

    #[test]
    fn without_a_bus_there_are_no_services() {
        let bus = Bus::at("unix:path=/nowhere/perch-has-no-bus");
        assert!(!Services::on(bus).may_have(PASSWORD_STORE));
    }

    #[test]
    fn plasma_is_known_by_its_name_among_the_desktops() {
        assert!(is_plasma("KDE"));
        assert!(is_plasma("custom:kde"));
        assert!(!is_plasma("ubuntu:GNOME"));
        assert!(!is_plasma(""));
    }

    fn with_plasma_parts(parts: &[&str]) -> tempfile::TempDir {
        let data = tempfile::tempdir().unwrap();
        for part in parts {
            let part = data.path().join(part);
            std::fs::create_dir_all(&part).unwrap();
            std::fs::write(part.join("metadata.json"), "{}").unwrap();
        }
        data
    }

    #[test]
    fn a_users_copy_overrides_only_a_part_that_is_also_installed() {
        let [tray, cameras, wallpaper] = PLASMA_PARTS;
        let home = with_plasma_parts(&[tray, wallpaper]);
        let system = with_plasma_parts(&[tray, cameras]);
        let (own, shared) = (home.path(), system.path().to_owned());
        let none: [PathBuf; 0] = [];
        assert_eq!(
            parts_overriding(own, &["/nowhere".into(), shared.clone()]),
            [own.join(tray)]
        );
        assert_eq!(parts_overriding(own, &[]), none);
        assert_eq!(parts_overriding(own, &[own.to_owned()]), none);
        assert_eq!(parts_overriding(Path::new("/nowhere"), &[shared]), none);
    }

    #[test]
    fn plasma_parts_are_named_as_the_installer_names_them() {
        let script = include_str!("../packaging/install.sh");
        let installed: Vec<String> = script
            .lines()
            .filter_map(|line| line.strip_prefix("plasma_part "))
            .filter_map(|line| line.split(' ').nth(1))
            .map(|part| format!("plasma/{part}"))
            .collect();
        assert_eq!(installed, PLASMA_PARTS);
    }

    fn with_an_application(file: &str, text: &str) -> tempfile::TempDir {
        let data = tempfile::tempdir().unwrap();
        let applications = data.path().join("applications");
        std::fs::create_dir(&applications).unwrap();
        std::fs::write(applications.join(file), text).unwrap();
        data
    }

    fn opened_by(file: &str, text: &str) -> bool {
        let data = with_an_application(file, text);
        opens_system_settings(&["/nowhere".into(), data.path().to_owned()])
    }

    #[test]
    fn system_settings_needs_an_application_that_opens_its_links() {
        let handler = "[Desktop Entry]\nMimeType=text/plain;x-scheme-handler/systemsettings;\n";
        assert!(opened_by("settings.desktop", handler));
        assert!(!opened_by("settings.desktop.bak", handler));
        assert!(!opened_by(
            "systemsettings.desktop",
            "[Desktop Entry]\nExec=systemsettings\n"
        ));
        assert!(!opened_by(
            "other.desktop",
            "MimeType=x-scheme-handler/systemsettings-too;\n"
        ));
        assert!(!opens_system_settings(&[]));
    }
}
