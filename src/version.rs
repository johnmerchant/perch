use semver::Version;
use version_compare::Part;

fn without_v(text: &str) -> &str {
    let text = text.trim();
    text.strip_prefix(['v', 'V']).unwrap_or(text)
}

pub fn major_minor(text: &str) -> Option<(u64, u64)> {
    let version = version_compare::Version::from(without_v(text))?;
    match version.parts() {
        [Part::Number(major), Part::Number(minor), ..] => {
            Some((u64::try_from(*major).ok()?, u64::try_from(*minor).ok()?))
        }
        _ => None,
    }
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
