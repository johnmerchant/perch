use std::path::{Path, PathBuf};

pub fn file_url(path: &Path) -> String {
    url::Url::from_file_path(path).map_or_else(
        |()| format!("file://{}", path.display()),
        |url| url.to_string(),
    )
}

pub fn local_path(text: &str) -> PathBuf {
    if text.starts_with("file://") {
        if let Ok(url) = url::Url::parse(text) {
            if let Ok(path) = url.to_file_path() {
                return path;
            }
        }
        return PathBuf::from(text.strip_prefix("file://").unwrap_or(text));
    }
    PathBuf::from(text)
}
