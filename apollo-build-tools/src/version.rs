use crate::commits::BumpLevel;
use crate::services::FileOps;
use miette::{IntoDiagnostic, Result};
use semver::{Prerelease, Version};
use std::collections::HashMap;
use std::path::Path;

/// Resolved publish configuration with associated data
#[derive(Debug, Clone)]
pub(crate) enum ResolvedPublish {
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
/// and both are being released, we need to update A's dependency on B to:
/// - Add the exact version being released
/// - Add the registry (for private registry publishing)
///
/// The path is kept for local development. When cargo publish runs, it uses
/// the version and registry fields to reference the published dependency.
pub(crate) fn update_dependency_versions(
    cargo_toml_path: &Path,
    version_map: &HashMap<String, Version>,
    publish: Option<&ResolvedPublish>,
    fs: &dyn FileOps,
) -> Result<()> {
    with_cargo_toml(cargo_toml_path, fs, |doc| {
        for_each_dep_table(doc, |deps| {
            for (dep_name, new_version) in version_map {
                if let Some(dep) = deps.get_mut(dep_name)
                    && let Some(table) = dep.as_table_like_mut()
                    && table.contains_key("path")
                {
                    // Always add version
                    table.insert(
                        "version",
                        toml_edit::Item::Value(clean_value(&new_version.to_string())),
                    );

                    // Add registry for private registry publishing
                    if let Some(ResolvedPublish::Registry { name }) = publish {
                        table.insert("registry", toml_edit::Item::Value(clean_value(name)));
                    }
                }
            }
        });
    })
}

/// Update external git dependencies to use registry versions
///
/// This is called after external git dependencies have been published to the registry.
/// It converts git dependencies like:
///   `saphyr = { git = "https://...", rev = "abc123", version = "0.0.6" }`
/// To registry dependencies like:
///   `saphyr = { version = "=0.0.7-apollo.abc12345", registry = "my-registry" }`
pub(crate) fn update_git_deps_to_registry(
    cargo_toml_path: &Path,
    published_versions: &HashMap<String, Version>,
    registry_name: &str,
    fs: &dyn FileOps,
) -> Result<()> {
    with_cargo_toml(cargo_toml_path, fs, |doc| {
        for_each_dep_table(doc, |deps| {
            for (dep_name, published_version) in published_versions {
                // Try both hyphenated and underscored versions of the name
                // Cargo.toml may use either format
                let underscore_name = dep_name.replace('-', "_");
                let names_to_try = [dep_name.as_str(), underscore_name.as_str()];

                for name in names_to_try {
                    if let Some(dep) = deps.get_mut(name)
                        && let Some(table) = dep.as_table_like_mut()
                        && table.contains_key("git")
                    {
                        // Remove git-related keys
                        table.remove("git");
                        table.remove("rev");
                        table.remove("branch");
                        table.remove("tag");

                        // Set exact version requirement
                        let exact_version = format!("={}", published_version);
                        table.insert(
                            "version",
                            toml_edit::Item::Value(clean_value(&exact_version)),
                        );

                        // Add registry
                        table.insert(
                            "registry",
                            toml_edit::Item::Value(clean_value(registry_name)),
                        );

                        break; // Found it, no need to try other name variants
                    }
                }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::FakeFileOps;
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

        update_dependency_versions(&cargo_toml_path(), &version_map, None, &fs).unwrap();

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
    fn test_update_dependency_versions_with_registry() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
apollo-errors-derive = { path = "../apollo-errors-derive" }
external-crate = "1.0"
"#,
        )]);

        let mut version_map = HashMap::new();
        version_map.insert(
            "apollo-errors-derive".to_string(),
            Version::parse("0.1.2").unwrap(),
        );

        let publish = ResolvedPublish::Registry {
            name: "my-registry".to_string(),
        };

        update_dependency_versions(&cargo_toml_path(), &version_map, Some(&publish), &fs).unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        // Verify version is added
        assert!(
            result.contains(r#"version = "0.1.2""#),
            "Version should be present. Got:\n{}",
            result
        );

        // Verify registry is added
        assert!(
            result.contains(r#"registry = "my-registry""#),
            "Registry should be present. Got:\n{}",
            result
        );

        // Verify path is still present
        assert!(
            result.contains("path"),
            "Path should still be present. Got:\n{}",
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
    fn test_update_git_deps_to_registry() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
saphyr = { git = "https://github.com/saphyr-rs/saphyr", rev = "001b7092", version = "0.0.6" }
other-crate = "1.0"
"#,
        )]);

        let mut published_versions = HashMap::new();
        published_versions.insert(
            "saphyr".to_string(),
            Version::parse("0.0.7-apollo.001b7092").unwrap(),
        );

        update_git_deps_to_registry(
            &cargo_toml_path(),
            &published_versions,
            "my-private-registry",
            &fs,
        )
        .unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        // Verify git and rev are removed
        assert!(
            !result.contains("git ="),
            "git should be removed. Got:\n{}",
            result
        );
        assert!(
            !result.contains("rev ="),
            "rev should be removed. Got:\n{}",
            result
        );

        // Verify exact version is set
        assert!(
            result.contains(r#"version = "=0.0.7-apollo.001b7092""#),
            "Exact version should be set. Got:\n{}",
            result
        );

        // Verify registry is added
        assert!(
            result.contains(r#"registry = "my-private-registry""#),
            "Registry should be added. Got:\n{}",
            result
        );

        // Verify other-crate is untouched
        assert!(
            result.contains(r#"other-crate = "1.0""#),
            "Other crate should be untouched. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_update_git_deps_to_registry_multiple_crates() {
        // Test that multiple crates from the same git repo are all converted
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
saphyr = { git = "https://github.com/saphyr-rs/saphyr", rev = "001b7092", version = "0.0.6" }
saphyr-parser = { git = "https://github.com/saphyr-rs/saphyr", rev = "001b7092", version = "0.0.6" }
"#,
        )]);

        let mut published_versions = HashMap::new();
        // Both crates should be in the map
        published_versions.insert(
            "saphyr".to_string(),
            Version::parse("0.0.7-apollo.001b7092").unwrap(),
        );
        published_versions.insert(
            "saphyr-parser".to_string(),
            Version::parse("0.0.7-apollo.001b7092").unwrap(),
        );

        update_git_deps_to_registry(
            &cargo_toml_path(),
            &published_versions,
            "my-private-registry",
            &fs,
        )
        .unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        // Both saphyr and saphyr-parser should be converted
        assert!(
            !result.contains("git ="),
            "All git deps should be converted. Got:\n{}",
            result
        );
        assert!(
            result
                .matches(r#"version = "=0.0.7-apollo.001b7092""#)
                .count()
                == 2,
            "Both crates should have the new version. Got:\n{}",
            result
        );
        assert!(
            result
                .matches(r#"registry = "my-private-registry""#)
                .count()
                == 2,
            "Both crates should have the registry. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_update_git_deps_to_registry_underscore_name() {
        // Test that underscore-named deps in Cargo.toml are found with hyphenated map keys
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
saphyr_parser = { git = "https://github.com/saphyr-rs/saphyr", rev = "001b7092", version = "0.0.6" }
"#,
        )]);

        let mut published_versions = HashMap::new();
        // Map has hyphenated name, but Cargo.toml has underscored name
        published_versions.insert(
            "saphyr-parser".to_string(),
            Version::parse("0.0.7-apollo.001b7092").unwrap(),
        );

        update_git_deps_to_registry(
            &cargo_toml_path(),
            &published_versions,
            "my-private-registry",
            &fs,
        )
        .unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        // Should be converted despite name format mismatch
        assert!(
            !result.contains("git ="),
            "git should be removed. Got:\n{}",
            result
        );
        assert!(
            result.contains(r#"version = "=0.0.7-apollo.001b7092""#),
            "Version should be updated. Got:\n{}",
            result
        );
        assert!(
            result.contains(r#"registry = "my-private-registry""#),
            "Registry should be added. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_update_dependency_versions_crates_io_no_registry() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
apollo-errors-derive = { path = "../apollo-errors-derive" }
"#,
        )]);

        let mut version_map = HashMap::new();
        version_map.insert(
            "apollo-errors-derive".to_string(),
            Version::parse("0.1.2").unwrap(),
        );

        let publish = ResolvedPublish::CratesIo;

        update_dependency_versions(&cargo_toml_path(), &version_map, Some(&publish), &fs).unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        // Verify version is added
        assert!(
            result.contains(r#"version = "0.1.2""#),
            "Version should be present. Got:\n{}",
            result
        );

        // Verify registry is NOT added for crates.io
        assert!(
            !result.contains("registry"),
            "Registry should NOT be present for crates.io. Got:\n{}",
            result
        );

        // Verify path is still present
        assert!(
            result.contains("path"),
            "Path should still be present. Got:\n{}",
            result
        );
    }
}
