use semver::Version;

fn without_v(text: &str) -> &str {
    let text = text.trim();
    text.strip_prefix(['v', 'V']).unwrap_or(text)
}

pub fn major_minor(text: &str) -> Option<(u64, u64)> {
    let (major, rest) = without_v(text).split_once('.')?;
    let minor = rest.split(|c: char| !c.is_ascii_digit()).next()?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

pub fn at_least(version: &str, major: u64, minor: u64) -> bool {
    major_minor(version).is_some_and(|v| v >= (major, minor))
}

pub fn stable(version: &str) -> Option<Version> {
    let version = Version::parse(without_v(version)).ok()?;
    (version.pre.is_empty() && version.build.is_empty()).then_some(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frigate_build_need_not_be_a_semantic_version() {
        for build in [
            "0.18.0",
            "v0.18.0",
            "0.18",
            "0.18-dev",
            "0.18.0-0123456",
            "0.18.0-my_branch",
            "0.18.0.1",
        ] {
            assert_eq!(major_minor(build), Some((0, 18)), "{build}");
        }
        for unknown in ["", "dev", "0", "0.", ".18", "0.x"] {
            assert_eq!(major_minor(unknown), None, "{unknown}");
        }
    }
}
