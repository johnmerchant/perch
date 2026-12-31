use semver::Version;

fn without_v(text: &str) -> &str {
    let text = text.trim();
    text.strip_prefix('v')
        .or_else(|| text.strip_prefix('V'))
        .unwrap_or(text)
}

pub fn parse(text: &str) -> Option<Version> {
    let text = without_v(text);
    if let Ok(version) = Version::parse(text) {
        return Some(version);
    }
    let (major, minor) = text.split_once('.')?;
    if minor.contains('.')
        || major.is_empty()
        || minor.is_empty()
        || !major.bytes().all(|b| b.is_ascii_digit())
        || !minor.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Version::parse(&format!("{major}.{minor}.0")).ok()
}

pub fn at_least(version: &str, major: u64, minor: u64) -> bool {
    parse(version).is_some_and(|v| (v.major, v.minor) >= (major, minor))
}

pub fn stable(version: &str) -> Option<Version> {
    let version = Version::parse(without_v(version)).ok()?;
    (version.pre.is_empty() && version.build.is_empty()).then_some(version)
}
