use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use tempfile::NamedTempFile;

const AS_THE_UMASK_ALLOWS: u32 = 0o666;

fn make_folder_of(file: &Path) -> std::io::Result<&Path> {
    let folder = file
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(folder)?;
    Ok(folder)
}

pub fn replace_private(file: &Path, text: &str) -> std::io::Result<()> {
    let mut whole = NamedTempFile::new_in(make_folder_of(file)?)?;
    whole.write_all(text.as_bytes())?;
    whole.persist(file).map_err(|e| e.error)?;
    Ok(())
}

pub fn part_of_download(dest: &Path) -> std::io::Result<NamedTempFile> {
    tempfile::Builder::new()
        .prefix(".perch-")
        .suffix(".part")
        .permissions(std::fs::Permissions::from_mode(AS_THE_UMASK_ALLOWS))
        .tempfile_in(make_folder_of(dest)?)
}

pub fn sanitized_name(name: &str) -> String {
    if name.chars().all(|c| c == '.') {
        return String::new();
    }
    sanitize_filename::sanitize_with_options(
        name,
        sanitize_filename::Options {
            windows: false,
            truncate: true,
            replacement: "_",
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(file: &Path) -> u32 {
        std::fs::metadata(file).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn a_download_is_as_readable_as_any_new_file_and_settings_are_private() {
        let folder = tempfile::tempdir().unwrap();
        let ordinary = folder.path().join("ordinary");
        std::fs::write(&ordinary, "").unwrap();
        let clip = folder.path().join("new/clip.mp4");
        part_of_download(&clip).unwrap().persist(&clip).unwrap();
        assert_eq!(mode(&clip), mode(&ordinary));

        let settings = folder.path().join("settings/servers.json");
        replace_private(&settings, "old").unwrap();
        replace_private(&settings, "new").unwrap();
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "new");
        assert_eq!(mode(&settings), 0o600);
        let beside = std::fs::read_dir(settings.parent().unwrap()).unwrap();
        assert_eq!(beside.count(), 1);
    }

    #[test]
    fn a_name_is_one_path_component() {
        assert_eq!(sanitized_name("a/b\\c:d\u{7}"), "a_b_c_d_");
        assert_eq!(sanitized_name("Türe #1, 50%"), "Türe #1, 50%");
        assert_eq!(sanitized_name(".."), "");
        assert_eq!(sanitized_name(&"ü".repeat(200)).len(), 254);
    }
}
