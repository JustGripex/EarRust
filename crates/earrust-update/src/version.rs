//! Which versions count as an update.

use semver::Version;

/// Reads a release tag, `v1.2.3` or `1.2.3`.
pub(crate) fn parse_tag(tag: &str) -> Option<Version> {
    Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()
}

/// Strictly newer by semver precedence, which ignores build metadata.
pub(crate) fn is_newer(candidate: &Version, current: &Version) -> bool {
    candidate.cmp_precedence(current).is_gt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).expect(text)
    }

    #[test]
    fn tags() {
        assert_eq!(parse_tag("v1.2.3"), Some(version("1.2.3")));
        assert_eq!(parse_tag("1.2.3-rc.1"), Some(version("1.2.3-rc.1")));
        for tag in [
            "",
            "v",
            "vv1.2.3",
            "V1.2.3",
            "v1.2",
            "v1.25.3551.0",
            "v01.2.3",
            "nightly",
            " v1.2.3",
            "v99999999999999999999.0.0",
        ] {
            assert_eq!(parse_tag(tag), None, "{tag}");
        }
    }

    #[test]
    fn each_version_is_newer_than_all_before_it() {
        let ascending = [
            "0.9.9",
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
            "1.0.1",
            "1.9.0",
            "1.10.0",
            "2.0.0",
        ]
        .map(version);
        for (i, a) in ascending.iter().enumerate() {
            for (j, b) in ascending.iter().enumerate() {
                assert_eq!(is_newer(a, b), i > j, "{a} against {b}");
            }
        }
    }

    #[test]
    fn build_metadata_is_not_an_update() {
        assert!(!is_newer(&version("1.0.0+2"), &version("1.0.0+1")));
        assert!(!is_newer(&version("1.0.0+2"), &version("1.0.0")));
        assert!(is_newer(&version("1.0.1+1"), &version("1.0.0+2")));
    }
}
