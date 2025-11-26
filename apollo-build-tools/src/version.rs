use crate::commits::BumpLevel;
use miette::{IntoDiagnostic, Result};
use semver::{Prerelease, Version};
use std::collections::HashMap;
use std::path::Path;

/// Update the version in a Cargo.toml file
pub(crate) fn update_cargo_toml_version(
    cargo_toml_path: &Path,
    new_version: &Version,
) -> Result<()> {
    let content = std::fs::read_to_string(cargo_toml_path).into_diagnostic()?;
    let mut doc = content
        .parse::<toml_edit::DocumentMut>()
        .into_diagnostic()?;
    doc["package"]["version"] = toml_edit::value(new_version.to_string());
    std::fs::write(cargo_toml_path, doc.to_string()).into_diagnostic()?;
    Ok(())
}

/// Update dependency versions in a Cargo.toml file
///
/// This is needed when releasing multiple crates together - if crate A depends on crate B,
/// and both are being released with prerelease versions (e.g., `-rc.1`), we need to update
/// A's dependency on B to use the exact prerelease version.
pub(crate) fn update_dependency_versions(
    cargo_toml_path: &Path,
    version_map: &HashMap<String, Version>,
) -> Result<()> {
    let content = std::fs::read_to_string(cargo_toml_path).into_diagnostic()?;
    let mut doc = content
        .parse::<toml_edit::DocumentMut>()
        .into_diagnostic()?;

    // Update dependencies in all dependency tables
    for table_name in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(deps) = doc.get_mut(table_name).and_then(|t| t.as_table_mut()) {
            update_deps_table(deps, version_map);
        }
    }

    std::fs::write(cargo_toml_path, doc.to_string()).into_diagnostic()?;
    Ok(())
}

fn update_deps_table(deps: &mut toml_edit::Table, version_map: &HashMap<String, Version>) {
    for (dep_name, new_version) in version_map {
        if let Some(dep) = deps.get_mut(dep_name) {
            // Handle both inline table { version = "x", path = "..." } and simple "version" string
            if let Some(table) = dep.as_table_like_mut() {
                // Only update if this is a path dependency (workspace internal)
                if table.contains_key("path") {
                    // Create value without trailing whitespace decoration
                    let mut value = toml_edit::Value::from(new_version.to_string());
                    value.decor_mut().set_suffix("");
                    table.insert("version", toml_edit::Item::Value(value));
                }
            }
        }
    }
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

    #[test]
    fn test_update_dependency_versions_no_trailing_space() {
        let cargo_toml = r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
apollo-errors-core = {path = "../apollo-errors-core", version = "0.1.0"}
apollo-errors-derive = {path = "../apollo-errors-derive", version = "0.1.0"}
external-crate = "1.0"
"#;

        let temp_dir = std::env::temp_dir();
        let path = temp_dir.join("test_update_dep_versions_cargo.toml");
        std::fs::write(&path, cargo_toml).unwrap();

        let mut version_map = HashMap::new();
        version_map.insert(
            "apollo-errors-core".to_string(),
            Version::parse("0.1.0-rc.1").unwrap(),
        );
        version_map.insert(
            "apollo-errors-derive".to_string(),
            Version::parse("0.1.0-rc.1").unwrap(),
        );

        update_dependency_versions(&path, &version_map).unwrap();

        let result = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).ok();

        // Verify no trailing space before closing brace
        assert!(
            result.contains(r#"version = "0.1.0-rc.1"}"#),
            "Should not have trailing space before closing brace. Got:\n{}",
            result
        );
        assert!(
            !result.contains(r#"version = "0.1.0-rc.1" }"#),
            "Should not have trailing space before closing brace. Got:\n{}",
            result
        );
    }
}
