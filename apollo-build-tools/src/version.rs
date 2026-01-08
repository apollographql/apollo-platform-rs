use crate::commits::BumpLevel;
use crate::core::config::PublishStrategy;
use miette::{IntoDiagnostic, Result};
use semver::{Prerelease, Version};
use std::collections::HashMap;
use std::path::Path;

/// Resolved dependency format with all data needed for conversion
#[derive(Debug, Clone)]
pub enum DependencyFormat {
    /// Git+tag format: `{ git = "url", tag = "crate@1.0.0", version = "1.0.0" }`
    Git { repo_url: String },
    /// Crates.io format: `{ version = "1.0.0" }`
    CratesIo,
    /// Private registry format: `{ version = "1.0.0", registry = "name" }`
    Registry { name: String },
}

impl DependencyFormat {
    /// Create from publish strategy and additional config
    pub fn from_strategy(
        strategy: PublishStrategy,
        repo_url: &str,
        registry_name: Option<&str>,
    ) -> Result<Self> {
        match strategy {
            PublishStrategy::Git => Ok(Self::Git {
                repo_url: repo_url.to_string(),
            }),
            PublishStrategy::CratesIo => Ok(Self::CratesIo),
            PublishStrategy::Registry => {
                let name = registry_name.ok_or_else(|| {
                    miette::miette!("Registry strategy requires registry name")
                })?;
                Ok(Self::Registry {
                    name: name.to_string(),
                })
            }
        }
    }
}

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

/// Convert path dependencies to release format based on strategy
///
/// This transforms internal workspace dependencies from path-based to either:
/// - Git+tag references (for git-based distribution)
/// - Crates.io references (for crates.io publishing)
/// - Private registry references
///
/// This is called when preparing the final release branch, not for RC branches.
pub(crate) fn convert_path_to_release_deps(
    cargo_toml_path: &Path,
    version_map: &HashMap<String, Version>,
    format: &DependencyFormat,
) -> Result<()> {
    let content = std::fs::read_to_string(cargo_toml_path).into_diagnostic()?;
    let mut doc = content
        .parse::<toml_edit::DocumentMut>()
        .into_diagnostic()?;

    // Update dependencies in all dependency tables
    for table_name in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(deps) = doc.get_mut(table_name).and_then(|t| t.as_table_mut()) {
            convert_deps_table(deps, version_map, format);
        }
    }

    std::fs::write(cargo_toml_path, doc.to_string()).into_diagnostic()?;
    Ok(())
}

fn convert_deps_table(
    deps: &mut toml_edit::Table,
    version_map: &HashMap<String, Version>,
    format: &DependencyFormat,
) {
    for (dep_name, new_version) in version_map {
        if let Some(dep) = deps.get_mut(dep_name)
            && let Some(table) = dep.as_table_like_mut()
        {
            // Only convert if this is a path dependency (workspace internal)
            if table.contains_key("path") {
                // Remove path - it's no longer valid for publishing
                table.remove("path");

                // Add version (without trailing whitespace)
                let mut version_value = toml_edit::Value::from(new_version.to_string());
                version_value.decor_mut().set_suffix("");
                table.insert("version", toml_edit::Item::Value(version_value));

                match format {
                    DependencyFormat::Git { repo_url } => {
                        // Add git URL and tag
                        let mut git_value = toml_edit::Value::from(repo_url.clone());
                        git_value.decor_mut().set_suffix("");
                        table.insert("git", toml_edit::Item::Value(git_value));

                        let tag = tag_name(dep_name, new_version);
                        let mut tag_value = toml_edit::Value::from(tag);
                        tag_value.decor_mut().set_suffix("");
                        table.insert("tag", toml_edit::Item::Value(tag_value));
                    }
                    DependencyFormat::Registry { name, .. } => {
                        // Add registry name
                        let mut registry_value = toml_edit::Value::from(name.clone());
                        registry_value.decor_mut().set_suffix("");
                        table.insert("registry", toml_edit::Item::Value(registry_value));
                    }
                    DependencyFormat::CratesIo => {
                        // No additional fields needed - version alone is sufficient
                    }
                }
            }
        }
    }
}

/// Update a dependency to pin it to a specific version using the given format
///
/// This is used for "repin" actions where a crate is NOT being released
/// but its dependency on a released crate needs to be pinned.
/// Removes the path and replaces it with the appropriate format.
pub(crate) fn repin_dependency(
    cargo_toml_path: &Path,
    dep_name: &str,
    new_version: &Version,
    format: &DependencyFormat,
) -> Result<()> {
    let content = std::fs::read_to_string(cargo_toml_path).into_diagnostic()?;
    let mut doc = content
        .parse::<toml_edit::DocumentMut>()
        .into_diagnostic()?;

    // Update dependency in all dependency tables
    for table_name in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(deps) = doc.get_mut(table_name).and_then(|t| t.as_table_mut()) {
            repin_dep_in_table(deps, dep_name, new_version, format);
        }
    }

    std::fs::write(cargo_toml_path, doc.to_string()).into_diagnostic()?;
    Ok(())
}

fn repin_dep_in_table(
    deps: &mut toml_edit::Table,
    dep_name: &str,
    new_version: &Version,
    format: &DependencyFormat,
) {
    if let Some(dep) = deps.get_mut(dep_name)
        && let Some(table) = dep.as_table_like_mut()
    {
        // Only repin if this is a path dependency (workspace internal)
        if table.contains_key("path") {
            // Remove path - Cargo doesn't allow both path and git/registry
            table.remove("path");

            // Add version
            let mut version_value = toml_edit::Value::from(new_version.to_string());
            version_value.decor_mut().set_suffix("");
            table.insert("version", toml_edit::Item::Value(version_value));

            match format {
                DependencyFormat::Git { repo_url } => {
                    // Add git URL and tag
                    let mut git_value = toml_edit::Value::from(repo_url.clone());
                    git_value.decor_mut().set_suffix("");
                    table.insert("git", toml_edit::Item::Value(git_value));

                    let tag = tag_name(dep_name, new_version);
                    let mut tag_value = toml_edit::Value::from(tag);
                    tag_value.decor_mut().set_suffix("");
                    table.insert("tag", toml_edit::Item::Value(tag_value));
                }
                DependencyFormat::Registry { name, .. } => {
                    // Add registry name
                    let mut registry_value = toml_edit::Value::from(name.clone());
                    registry_value.decor_mut().set_suffix("");
                    table.insert("registry", toml_edit::Item::Value(registry_value));
                }
                DependencyFormat::CratesIo => {
                    // No additional fields needed - version alone is sufficient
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
    format!("{crate_name}@{version}")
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
    fn test_update_cargo_toml_version_existing() {
        let cargo_toml = r#"[package]
name = "test-crate"
version = "0.1.0"
edition = "2021"
"#;

        let temp_dir = std::env::temp_dir();
        let path = temp_dir.join("test_update_existing_version.toml");
        std::fs::write(&path, cargo_toml).unwrap();

        update_cargo_toml_version(&path, &Version::new(2, 0, 0)).unwrap();

        let result = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).ok();

        assert!(
            result.contains(r#"version = "2.0.0""#),
            "Version should be updated. Got:\n{}",
            result
        );
        assert!(
            !result.contains(r#"version = "0.1.0""#),
            "Old version should be replaced. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_update_cargo_toml_version_missing() {
        // This tests the case where version field doesn't exist (like apollo-errors-derive)
        let cargo_toml = r#"[package]
name = "test-crate"
edition = "2021"

[dependencies]
something = "1.0"
"#;

        let temp_dir = std::env::temp_dir();
        let path = temp_dir.join("test_update_missing_version.toml");
        std::fs::write(&path, cargo_toml).unwrap();

        update_cargo_toml_version(&path, &Version::new(1, 0, 0)).unwrap();

        let result = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).ok();

        assert!(
            result.contains(r#"version = "1.0.0""#),
            "Version should be added. Got:\n{}",
            result
        );
    }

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
        assert_eq!(tag_name("apollo-cache", &v), "apollo-cache@1.2.3");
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

    #[test]
    fn test_convert_path_to_git_deps() {
        let cargo_toml = r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
apollo-errors-core = { path = "../apollo-errors-core" }
apollo-errors-derive = { path = "../apollo-errors-derive" }
external-crate = "1.0"
"#;

        let temp_dir = std::env::temp_dir();
        let path = temp_dir.join("test_convert_git_deps_cargo.toml");
        std::fs::write(&path, cargo_toml).unwrap();

        let mut version_map = HashMap::new();
        version_map.insert(
            "apollo-errors-core".to_string(),
            Version::parse("1.0.0").unwrap(),
        );
        version_map.insert(
            "apollo-errors-derive".to_string(),
            Version::parse("1.0.0").unwrap(),
        );

        let format = DependencyFormat::Git {
            repo_url: "https://github.com/apollographql/apollo-platform-rs".to_string(),
        };

        convert_path_to_release_deps(&path, &version_map, &format).unwrap();

        let result = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).ok();

        // Verify path is removed
        assert!(
            !result.contains("path"),
            "Path should be removed. Got:\n{}",
            result
        );

        // Verify git URL is added
        assert!(
            result.contains("https://github.com/apollographql/apollo-platform-rs"),
            "Git URL should be present. Got:\n{}",
            result
        );

        // Verify tag is added
        assert!(
            result.contains("apollo-errors-core@1.0.0"),
            "Tag for apollo-errors-core should be present. Got:\n{}",
            result
        );
        assert!(
            result.contains("apollo-errors-derive@1.0.0"),
            "Tag for apollo-errors-derive should be present. Got:\n{}",
            result
        );

        // Verify version is added
        assert!(
            result.contains(r#"version = "1.0.0""#),
            "Version should be present. Got:\n{}",
            result
        );

        // Verify external crate is untouched
        assert!(
            result.contains(r#"external-crate = "1.0""#),
            "External crate should be untouched. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_convert_path_to_crates_io_deps() {
        let cargo_toml = r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
apollo-errors = { path = "../apollo-errors" }
external-crate = "1.0"
"#;

        let temp_dir = std::env::temp_dir();
        let path = temp_dir.join("test_convert_cratesio_deps_cargo.toml");
        std::fs::write(&path, cargo_toml).unwrap();

        let mut version_map = HashMap::new();
        version_map.insert(
            "apollo-errors".to_string(),
            Version::parse("2.0.0").unwrap(),
        );

        let format = DependencyFormat::CratesIo;

        convert_path_to_release_deps(&path, &version_map, &format).unwrap();

        let result = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).ok();

        // Verify path is removed
        assert!(
            !result.contains("path"),
            "Path should be removed. Got:\n{}",
            result
        );

        // Verify no git URL (crates.io strategy)
        assert!(
            !result.contains("git"),
            "Git should not be present for crates.io strategy. Got:\n{}",
            result
        );

        // Verify no tag (crates.io strategy)
        assert!(
            !result.contains("tag"),
            "Tag should not be present for crates.io strategy. Got:\n{}",
            result
        );

        // Verify version is present
        assert!(
            result.contains(r#"version = "2.0.0""#),
            "Version should be present. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_convert_path_to_registry_deps() {
        let cargo_toml = r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
apollo-errors = { path = "../apollo-errors" }
external-crate = "1.0"
"#;

        let temp_dir = std::env::temp_dir();
        let path = temp_dir.join("test_convert_registry_deps_cargo.toml");
        std::fs::write(&path, cargo_toml).unwrap();

        let mut version_map = HashMap::new();
        version_map.insert(
            "apollo-errors".to_string(),
            Version::parse("3.0.0").unwrap(),
        );

        let format = DependencyFormat::Registry {
            name: "apollo-internal".to_string(),
        };

        convert_path_to_release_deps(&path, &version_map, &format).unwrap();

        let result = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).ok();

        // Verify path is removed
        assert!(
            !result.contains("path"),
            "Path should be removed. Got:\n{}",
            result
        );

        // Verify no git URL (registry strategy)
        assert!(
            !result.contains("git"),
            "Git should not be present for registry strategy. Got:\n{}",
            result
        );

        // Verify no tag (registry strategy)
        assert!(
            !result.contains("tag"),
            "Tag should not be present for registry strategy. Got:\n{}",
            result
        );

        // Verify registry is present
        assert!(
            result.contains(r#"registry = "apollo-internal""#),
            "Registry should be present. Got:\n{}",
            result
        );

        // Verify version is present
        assert!(
            result.contains(r#"version = "3.0.0""#),
            "Version should be present. Got:\n{}",
            result
        );

        // Verify external crate is untouched
        assert!(
            result.contains(r#"external-crate = "1.0""#),
            "External crate should be untouched. Got:\n{}",
            result
        );
    }
}
