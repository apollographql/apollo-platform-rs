use crate::commits::BumpLevel;
use miette::{IntoDiagnostic, Result};
use semver::Version;

/// Calculate the next version based on current version and bump level
pub fn bump_version(current: &Version, level: BumpLevel) -> Version {
    match level {
        BumpLevel::Major => Version::new(current.major + 1, 0, 0),
        BumpLevel::Minor => Version::new(current.major, current.minor + 1, 0),
        BumpLevel::Patch => Version::new(current.major, current.minor, current.patch + 1),
        BumpLevel::None => current.clone(),
    }
}

/// Parse a version string
pub fn parse_version(version: &str) -> Result<Version> {
    Version::parse(version).into_diagnostic()
}

/// Generate a tag name for a crate version
pub fn tag_name(crate_name: &str, version: &Version) -> String {
    format!("{crate_name}-v{version}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bump_patch() {
        let v = Version::new(1, 2, 3);
        assert_eq!(bump_version(&v, BumpLevel::Patch), Version::new(1, 2, 4));
    }

    #[test]
    fn test_bump_minor() {
        let v = Version::new(1, 2, 3);
        assert_eq!(bump_version(&v, BumpLevel::Minor), Version::new(1, 3, 0));
    }

    #[test]
    fn test_bump_major() {
        let v = Version::new(1, 2, 3);
        assert_eq!(bump_version(&v, BumpLevel::Major), Version::new(2, 0, 0));
    }

    #[test]
    fn test_tag_name() {
        let v = Version::new(1, 2, 3);
        assert_eq!(tag_name("apollo-cache", &v), "apollo-cache-v1.2.3");
    }
}
