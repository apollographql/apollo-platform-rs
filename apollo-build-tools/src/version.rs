use crate::commits::BumpLevel;
use crate::core::services::FileOps;
use miette::{IntoDiagnostic, Result};
use semver::{Prerelease, Version};
use std::collections::HashMap;
use std::path::Path;

/// Resolved publish configuration with associated data
///
/// Used to transform path dependencies into the appropriate format for release.
#[derive(Debug, Clone)]
pub enum ResolvedPublish {
    /// Git+tag format: `{ git = "url", tag = "crate@1.0.0", version = "1.0.0" }`
    Git { repo_url: String },
    /// Crates.io format: `{ version = "1.0.0" }`
    CratesIo,
    /// Private registry format: `{ version = "1.0.0", registry = "name" }`
    Registry { name: String },
}

// ============================================================================
// Cargo.toml modification helpers
// ============================================================================

/// Modify a Cargo.toml file with a processing function
fn with_cargo_toml<F>(cargo_toml_path: &Path, fs: &dyn FileOps, processor: F) -> Result<()>
where
    F: FnOnce(&mut toml_edit::DocumentMut),
{
    let content = fs.read(cargo_toml_path)?;
    let mut doc = content
        .parse::<toml_edit::DocumentMut>()
        .into_diagnostic()?;
    processor(&mut doc);
    fs.write(cargo_toml_path, &doc.to_string())?;
    Ok(())
}

/// Process all dependency tables (dependencies, dev-dependencies, build-dependencies)
fn for_each_dep_table<F>(doc: &mut toml_edit::DocumentMut, mut processor: F)
where
    F: FnMut(&mut toml_edit::Table),
{
    for table_name in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(deps) = doc.get_mut(table_name).and_then(|t| t.as_table_mut()) {
            processor(deps);
        }
    }
}

/// Create a toml_edit Value without trailing whitespace decoration
fn clean_value(s: &str) -> toml_edit::Value {
    let mut value = toml_edit::Value::from(s.to_string());
    value.decor_mut().set_suffix("");
    value
}

/// Apply release format to a path dependency, converting it to the specified format
fn apply_release_format(
    table: &mut dyn toml_edit::TableLike,
    new_version: &Version,
    dep_name: &str,
    format: &ResolvedPublish,
) {
    // Remove path - it's no longer valid for publishing
    table.remove("path");

    // Add version
    table.insert(
        "version",
        toml_edit::Item::Value(clean_value(&new_version.to_string())),
    );

    match format {
        ResolvedPublish::Git { repo_url } => {
            table.insert("git", toml_edit::Item::Value(clean_value(repo_url)));
            let tag = tag_name(dep_name, new_version);
            table.insert("tag", toml_edit::Item::Value(clean_value(&tag)));
        }
        ResolvedPublish::Registry { name } => {
            table.insert("registry", toml_edit::Item::Value(clean_value(name)));
        }
        ResolvedPublish::CratesIo => {
            // No additional fields needed - version alone is sufficient
        }
    }
}

// ============================================================================
// Public API
// ============================================================================

/// Update the version in a Cargo.toml file
pub(crate) fn update_cargo_toml_version(
    cargo_toml_path: &Path,
    new_version: &Version,
    fs: &dyn FileOps,
) -> Result<()> {
    with_cargo_toml(cargo_toml_path, fs, |doc| {
        doc["package"]["version"] = toml_edit::value(new_version.to_string());
    })
}

/// Update dependency versions in a Cargo.toml file
///
/// This is needed when releasing multiple crates together - if crate A depends on crate B,
/// and both are being released with prerelease versions (e.g., `-rc.1`), we need to update
/// A's dependency on B to use the exact prerelease version.
pub(crate) fn update_dependency_versions(
    cargo_toml_path: &Path,
    version_map: &HashMap<String, Version>,
    fs: &dyn FileOps,
) -> Result<()> {
    with_cargo_toml(cargo_toml_path, fs, |doc| {
        for_each_dep_table(doc, |deps| {
            for (dep_name, new_version) in version_map {
                if let Some(dep) = deps.get_mut(dep_name)
                    && let Some(table) = dep.as_table_like_mut()
                    && table.contains_key("path")
                {
                    table.insert(
                        "version",
                        toml_edit::Item::Value(clean_value(&new_version.to_string())),
                    );
                }
            }
        });
    })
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
    format: &ResolvedPublish,
    fs: &dyn FileOps,
) -> Result<()> {
    with_cargo_toml(cargo_toml_path, fs, |doc| {
        for_each_dep_table(doc, |deps| {
            for (dep_name, new_version) in version_map {
                if let Some(dep) = deps.get_mut(dep_name)
                    && let Some(table) = dep.as_table_like_mut()
                    && table.contains_key("path")
                {
                    apply_release_format(table, new_version, dep_name, format);
                }
            }
        });
    })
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
    format: &ResolvedPublish,
    fs: &dyn FileOps,
) -> Result<()> {
    with_cargo_toml(cargo_toml_path, fs, |doc| {
        for_each_dep_table(doc, |deps| {
            if let Some(dep) = deps.get_mut(dep_name)
                && let Some(table) = dep.as_table_like_mut()
                && table.contains_key("path")
            {
                apply_release_format(table, new_version, dep_name, format);
            }
        });
    })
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
    use crate::core::services::FakeFileOps;
    use std::path::PathBuf;

    fn cargo_toml_path() -> PathBuf {
        PathBuf::from("/workspace/Cargo.toml")
    }

    #[test]
    fn test_update_cargo_toml_version_existing() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"
edition = "2021"
"#,
        )]);

        update_cargo_toml_version(&cargo_toml_path(), &Version::new(2, 0, 0), &fs).unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();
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
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
edition = "2021"

[dependencies]
something = "1.0"
"#,
        )]);

        update_cargo_toml_version(&cargo_toml_path(), &Version::new(1, 0, 0), &fs).unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();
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
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
apollo-errors-core = {path = "../apollo-errors-core", version = "0.1.0"}
apollo-errors-derive = {path = "../apollo-errors-derive", version = "0.1.0"}
external-crate = "1.0"
"#,
        )]);

        let mut version_map = HashMap::new();
        version_map.insert(
            "apollo-errors-core".to_string(),
            Version::parse("0.1.0-rc.1").unwrap(),
        );
        version_map.insert(
            "apollo-errors-derive".to_string(),
            Version::parse("0.1.0-rc.1").unwrap(),
        );

        update_dependency_versions(&cargo_toml_path(), &version_map, &fs).unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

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
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
apollo-errors-core = { path = "../apollo-errors-core" }
apollo-errors-derive = { path = "../apollo-errors-derive" }
external-crate = "1.0"
"#,
        )]);

        let mut version_map = HashMap::new();
        version_map.insert(
            "apollo-errors-core".to_string(),
            Version::parse("1.0.0").unwrap(),
        );
        version_map.insert(
            "apollo-errors-derive".to_string(),
            Version::parse("1.0.0").unwrap(),
        );

        let format = ResolvedPublish::Git {
            repo_url: "https://github.com/apollographql/apollo-platform-rs".to_string(),
        };

        convert_path_to_release_deps(&cargo_toml_path(), &version_map, &format, &fs).unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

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
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
apollo-errors = { path = "../apollo-errors" }
external-crate = "1.0"
"#,
        )]);

        let mut version_map = HashMap::new();
        version_map.insert(
            "apollo-errors".to_string(),
            Version::parse("2.0.0").unwrap(),
        );

        let format = ResolvedPublish::CratesIo;

        convert_path_to_release_deps(&cargo_toml_path(), &version_map, &format, &fs).unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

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
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
apollo-errors = { path = "../apollo-errors" }
external-crate = "1.0"
"#,
        )]);

        let mut version_map = HashMap::new();
        version_map.insert(
            "apollo-errors".to_string(),
            Version::parse("3.0.0").unwrap(),
        );

        let format = ResolvedPublish::Registry {
            name: "apollo-internal".to_string(),
        };

        convert_path_to_release_deps(&cargo_toml_path(), &version_map, &format, &fs).unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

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

    #[test]
    fn test_repin_dependency_git() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
apollo-errors = { path = "../apollo-errors" }
external-crate = "1.0"
"#,
        )]);

        let format = ResolvedPublish::Git {
            repo_url: "https://github.com/apollographql/apollo-platform-rs".to_string(),
        };

        repin_dependency(
            &cargo_toml_path(),
            "apollo-errors",
            &Version::parse("1.0.0").unwrap(),
            &format,
            &fs,
        )
        .unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        assert!(
            !result.contains("path"),
            "Path should be removed. Got:\n{}",
            result
        );
        assert!(
            result.contains("https://github.com/apollographql/apollo-platform-rs"),
            "Git URL should be present. Got:\n{}",
            result
        );
        assert!(
            result.contains("apollo-errors@1.0.0"),
            "Tag should be present. Got:\n{}",
            result
        );
        assert!(
            result.contains(r#"version = "1.0.0""#),
            "Version should be present. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_repin_dependency_crates_io() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
apollo-errors = { path = "../apollo-errors" }
"#,
        )]);

        repin_dependency(
            &cargo_toml_path(),
            "apollo-errors",
            &Version::parse("2.0.0").unwrap(),
            &ResolvedPublish::CratesIo,
            &fs,
        )
        .unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        assert!(!result.contains("path"), "Path should be removed");
        assert!(!result.contains("git"), "Git should not be present");
        assert!(!result.contains("tag"), "Tag should not be present");
        assert!(
            result.contains(r#"version = "2.0.0""#),
            "Version should be present. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_repin_dependency_registry() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
apollo-errors = { path = "../apollo-errors" }
"#,
        )]);

        let format = ResolvedPublish::Registry {
            name: "apollo-internal".to_string(),
        };

        repin_dependency(
            &cargo_toml_path(),
            "apollo-errors",
            &Version::parse("3.0.0").unwrap(),
            &format,
            &fs,
        )
        .unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        assert!(!result.contains("path"), "Path should be removed");
        assert!(!result.contains("git"), "Git should not be present");
        assert!(
            result.contains(r#"registry = "apollo-internal""#),
            "Registry should be present. Got:\n{}",
            result
        );
        assert!(
            result.contains(r#"version = "3.0.0""#),
            "Version should be present. Got:\n{}",
            result
        );
    }
}
