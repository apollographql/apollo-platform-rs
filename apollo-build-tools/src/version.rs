use crate::commits::BumpLevel;
use miette::{IntoDiagnostic, Result};
use semver::{Prerelease, Version};
use std::path::Path;

/// Update the version in a Cargo.toml file
pub(crate) fn update_cargo_toml_version(cargo_toml_path: &Path, new_version: &Version) -> Result<()> {
    let content = std::fs::read_to_string(cargo_toml_path).into_diagnostic()?;
    let mut doc = content.parse::<toml_edit::DocumentMut>().into_diagnostic()?;
    doc["package"]["version"] = toml_edit::value(new_version.to_string());
    std::fs::write(cargo_toml_path, doc.to_string()).into_diagnostic()?;
    Ok(())
}

/// Calculate the next version based on current version and bump level
pub(crate) fn bump_version(current: &Version, level: BumpLevel) -> Version {
    match level {
        BumpLevel::Major => Version::new(current.major + 1, 0, 0),
        BumpLevel::Minor => Version::new(current.major, current.minor + 1, 0),
        BumpLevel::Patch => Version::new(current.major, current.minor, current.patch + 1),
        BumpLevel::None => current.clone(),
    }
}

/// Generate a tag name for a crate version
pub(crate) fn tag_name(crate_name: &str, version: &Version) -> String {
    format!("{crate_name}-v{version}")
}

/// Create an RC version from a base version
/// e.g., 0.1.0 -> 0.1.0-rc.1
pub(crate) fn make_rc_version(base: &Version, rc_number: u32) -> Version {
    let mut rc = base.clone();
    rc.pre = Prerelease::new(&format!("rc.{}", rc_number)).unwrap();
    rc
}

/// Increment the RC number of an existing RC version
/// e.g., 0.1.0-rc.1 -> 0.1.0-rc.2
#[allow(dead_code)]
pub(crate) fn increment_rc(version: &Version) -> Option<Version> {
    let pre = version.pre.as_str();
    if !pre.starts_with("rc.") {
        return None;
    }

    let rc_num: u32 = pre.strip_prefix("rc.")?.parse().ok()?;
    Some(make_rc_version(&strip_prerelease(version), rc_num + 1))
}

/// Strip the prerelease suffix from a version
/// e.g., 0.1.0-rc.3 -> 0.1.0
#[allow(dead_code)]
pub(crate) fn strip_prerelease(version: &Version) -> Version {
    Version::new(version.major, version.minor, version.patch)
}

/// Check if a version is an RC version
#[allow(dead_code)]
pub(crate) fn is_rc_version(version: &Version) -> bool {
    version.pre.as_str().starts_with("rc.")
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

    #[test]
    fn test_make_rc_version() {
        let v = Version::new(0, 1, 0);
        let rc = make_rc_version(&v, 1);
        assert_eq!(rc.to_string(), "0.1.0-rc.1");

        let rc2 = make_rc_version(&v, 5);
        assert_eq!(rc2.to_string(), "0.1.0-rc.5");
    }

    #[test]
    fn test_increment_rc() {
        let rc1 = Version::parse("0.1.0-rc.1").unwrap();
        let rc2 = increment_rc(&rc1).unwrap();
        assert_eq!(rc2.to_string(), "0.1.0-rc.2");

        let rc10 = Version::parse("1.2.3-rc.10").unwrap();
        let rc11 = increment_rc(&rc10).unwrap();
        assert_eq!(rc11.to_string(), "1.2.3-rc.11");
    }

    #[test]
    fn test_increment_rc_non_rc() {
        let v = Version::new(0, 1, 0);
        assert!(increment_rc(&v).is_none());

        let beta = Version::parse("0.1.0-beta.1").unwrap();
        assert!(increment_rc(&beta).is_none());
    }

    #[test]
    fn test_strip_prerelease() {
        let rc = Version::parse("0.1.0-rc.3").unwrap();
        assert_eq!(strip_prerelease(&rc), Version::new(0, 1, 0));

        let v = Version::new(1, 2, 3);
        assert_eq!(strip_prerelease(&v), Version::new(1, 2, 3));
    }

    #[test]
    fn test_is_rc_version() {
        assert!(is_rc_version(&Version::parse("0.1.0-rc.1").unwrap()));
        assert!(is_rc_version(&Version::parse("1.0.0-rc.10").unwrap()));
        assert!(!is_rc_version(&Version::new(0, 1, 0)));
        assert!(!is_rc_version(&Version::parse("0.1.0-beta.1").unwrap()));
    }
}
