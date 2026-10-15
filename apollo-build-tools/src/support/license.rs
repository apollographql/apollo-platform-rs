//! License policy checks for publishable crates

use crate::services::FileOps;
use crate::workspace::Workspace;
use miette::{IntoDiagnostic, Result, bail};
use std::path::Path;

/// Check that the workspace `LICENSE` file is present and that every named crate
/// has a `LICENSE` file at its root and an effective license matching
/// `default_license`, unless the crate is named in `mit_crates`, in which case it
/// must be `"MIT"`.
///
/// All violations are reported together.
pub(crate) fn validate_licenses(
    crate_names: &[&str],
    workspace: &Workspace,
    workspace_root: &Path,
    default_license: &str,
    mit_crates: &[String],
    fs: &dyn FileOps,
) -> Result<()> {
    let mut problems = Vec::new();

    // LICENSE file must exist at workspace root.
    let license_file = workspace_root.join("LICENSE");
    if !fs.exists(&license_file) {
        problems.push(format!(
            "LICENSE file not found at {}",
            license_file.display()
        ));
    }

    // Read the workspace-level license once (used when a crate inherits it).
    let workspace_cargo_toml = workspace_root.join("Cargo.toml");
    let workspace_license = effective_workspace_license(&workspace_cargo_toml, fs)?;

    for name in crate_names {
        let crate_license = if let Some(info) = workspace.get_crate(name) {
            let crate_root = workspace_root.join(&info.path);

            let crate_license_file = crate_root.join("LICENSE");
            if !fs.exists(&crate_license_file) {
                problems.push(format!(
                    "LICENSE file not found at {}",
                    crate_license_file.display()
                ));
            }

            let crate_toml = crate_root.join("Cargo.toml");
            effective_crate_license(&crate_toml, &workspace_license, fs)?
        } else {
            workspace_license.clone()
        };

        let expected = if mit_crates.iter().any(|c| c == name) {
            "MIT"
        } else {
            default_license
        };

        if crate_license != expected {
            problems.push(format!(
                "crate {name} has license {crate_license:?} but .build-tools/config.toml expects {expected:?}"
            ));
        }
    }

    if !problems.is_empty() {
        bail!(
            "license validation failed:\n{}",
            problems
                .iter()
                .map(|p| format!("  - {p}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }

    Ok(())
}

/// Read the `[workspace.package] license` string from a workspace `Cargo.toml`.
fn effective_workspace_license(workspace_toml: &Path, fs: &dyn FileOps) -> Result<String> {
    let content = fs.read(workspace_toml)?;
    let doc: toml_edit::DocumentMut = content.parse().into_diagnostic()?;
    doc.get("workspace")
        .and_then(|w| w.get("package"))
        .and_then(|p| p.get("license"))
        .and_then(|l| l.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| {
            miette::miette!(
                "No [workspace.package] license in {}",
                workspace_toml.display()
            )
        })
}

/// Read the effective license for a crate.
///
/// If the crate's `Cargo.toml` has `license = { workspace = true }`, returns
/// `workspace_license`. Otherwise returns the explicit string value.
fn effective_crate_license(
    crate_toml: &Path,
    workspace_license: &str,
    fs: &dyn FileOps,
) -> Result<String> {
    let content = fs.read(crate_toml)?;
    let doc: toml_edit::DocumentMut = content.parse().into_diagnostic()?;
    let license = doc.get("package").and_then(|p| p.get("license"));
    match license {
        // `license = { workspace = true }` — inherits from workspace
        Some(v) if v.is_inline_table() || v.is_table() => Ok(workspace_license.to_string()),
        // `license = "..."` — explicit string
        Some(v) => Ok(v
            .as_str()
            .ok_or_else(|| miette::miette!("invalid license field in {}", crate_toml.display()))?
            .to_string()),
        // No license field: treat as workspace inheritance
        None => Ok(workspace_license.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::FakeFileOps;
    use crate::workspace::CrateInfo;

    fn workspace_with_crate(name: &str, path: &str) -> Workspace {
        Workspace::from_crates(
            "https://github.com/test/repo",
            vec![CrateInfo::new(name, semver::Version::new(0, 2, 0), path)],
        )
    }

    #[test]
    fn passes_when_all_match() {
        let workspace = workspace_with_crate("crate-a", "crates/crate-a");
        let fs = FakeFileOps::with_files([
            ("/ws/LICENSE", "Elastic License 2.0 text"),
            (
                "/ws/Cargo.toml",
                "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
            ),
            ("/ws/crates/crate-a/LICENSE", "Elastic License 2.0 text"),
            (
                "/ws/crates/crate-a/Cargo.toml",
                "[package]\nname = \"crate-a\"\nlicense = { workspace = true }\n",
            ),
        ]);
        assert!(
            validate_licenses(
                &["crate-a"],
                &workspace,
                Path::new("/ws"),
                "Elastic-2.0",
                &[],
                &fs
            )
            .is_ok()
        );
    }

    #[test]
    fn fails_when_workspace_license_file_missing() {
        let workspace = workspace_with_crate("crate-a", "crates/crate-a");
        let fs = FakeFileOps::with_files([
            (
                "/ws/Cargo.toml",
                "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
            ),
            ("/ws/crates/crate-a/LICENSE", "Elastic License 2.0 text"),
            (
                "/ws/crates/crate-a/Cargo.toml",
                "[package]\nname = \"crate-a\"\nlicense = { workspace = true }\n",
            ),
        ]);
        let err = validate_licenses(
            &["crate-a"],
            &workspace,
            Path::new("/ws"),
            "Elastic-2.0",
            &[],
            &fs,
        )
        .unwrap_err();
        assert!(
            err.to_string()
                .contains("LICENSE file not found at /ws/LICENSE")
        );
    }

    #[test]
    fn fails_when_crate_license_file_missing() {
        let workspace = workspace_with_crate("crate-a", "crates/crate-a");
        let fs = FakeFileOps::with_files([
            ("/ws/LICENSE", "Elastic License 2.0 text"),
            (
                "/ws/Cargo.toml",
                "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
            ),
            (
                "/ws/crates/crate-a/Cargo.toml",
                "[package]\nname = \"crate-a\"\nlicense = { workspace = true }\n",
            ),
            // No /ws/crates/crate-a/LICENSE
        ]);
        let err = validate_licenses(
            &["crate-a"],
            &workspace,
            Path::new("/ws"),
            "Elastic-2.0",
            &[],
            &fs,
        )
        .unwrap_err();
        assert!(err.to_string().contains("LICENSE file not found"));
        assert!(err.to_string().contains("crates/crate-a"));
    }

    #[test]
    fn fails_when_crate_license_mismatches() {
        let workspace = workspace_with_crate("crate-a", "crates/crate-a");
        let fs = FakeFileOps::with_files([
            ("/ws/LICENSE", "Elastic License 2.0 text"),
            (
                "/ws/Cargo.toml",
                "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
            ),
            ("/ws/crates/crate-a/LICENSE", "Elastic License 2.0 text"),
            (
                "/ws/crates/crate-a/Cargo.toml",
                "[package]\nname = \"crate-a\"\nlicense = \"MIT\"\n",
            ),
        ]);
        let err = validate_licenses(
            &["crate-a"],
            &workspace,
            Path::new("/ws"),
            "Elastic-2.0",
            &[],
            &fs,
        )
        .unwrap_err();
        assert!(err.to_string().contains("crate-a"));
        assert!(err.to_string().contains("MIT"));
    }

    #[test]
    fn reports_every_violation_together() {
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateInfo::new("crate-a", semver::Version::new(0, 2, 0), "crates/crate-a"),
                CrateInfo::new("crate-b", semver::Version::new(0, 2, 0), "crates/crate-b"),
            ],
        );
        let fs = FakeFileOps::with_files([
            ("/ws/LICENSE", "Elastic License 2.0 text"),
            (
                "/ws/Cargo.toml",
                "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
            ),
            (
                "/ws/crates/crate-a/Cargo.toml",
                "[package]\nname = \"crate-a\"\nlicense = { workspace = true }\n",
            ),
            (
                "/ws/crates/crate-b/Cargo.toml",
                "[package]\nname = \"crate-b\"\nlicense = \"MIT\"\n",
            ),
        ]);
        let err = validate_licenses(
            &["crate-a", "crate-b"],
            &workspace,
            Path::new("/ws"),
            "Elastic-2.0",
            &[],
            &fs,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("crates/crate-a/LICENSE"));
        assert!(err.contains("crates/crate-b/LICENSE"));
        assert!(err.contains("expects \"Elastic-2.0\""));
    }

    #[test]
    fn workspace_inheritance_counts_as_match() {
        // license = { workspace = true } with workspace license = "Elastic-2.0" should pass
        let workspace = workspace_with_crate("crate-a", "crates/crate-a");
        let fs = FakeFileOps::with_files([
            ("/ws/LICENSE", "text"),
            (
                "/ws/Cargo.toml",
                "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
            ),
            ("/ws/crates/crate-a/LICENSE", "text"),
            (
                "/ws/crates/crate-a/Cargo.toml",
                "[package]\nname = \"crate-a\"\n[package.license]\nworkspace = true\n",
            ),
        ]);
        assert!(
            validate_licenses(
                &["crate-a"],
                &workspace,
                Path::new("/ws"),
                "Elastic-2.0",
                &[],
                &fs
            )
            .is_ok()
        );
    }

    #[test]
    fn passes_for_mit_crate_in_allow_list() {
        let workspace = workspace_with_crate("crate-a", "crates/crate-a");
        let fs = FakeFileOps::with_files([
            ("/ws/LICENSE", "Elastic License 2.0 text"),
            (
                "/ws/Cargo.toml",
                "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
            ),
            ("/ws/crates/crate-a/LICENSE", "MIT text"),
            (
                "/ws/crates/crate-a/Cargo.toml",
                "[package]\nname = \"crate-a\"\nlicense = \"MIT\"\n",
            ),
        ]);
        let mit_crates = ["crate-a".to_string()];
        assert!(
            validate_licenses(
                &["crate-a"],
                &workspace,
                Path::new("/ws"),
                "Elastic-2.0",
                &mit_crates,
                &fs
            )
            .is_ok()
        );
    }

    #[test]
    fn fails_when_allow_listed_crate_not_mit() {
        // crate-a is named in mit_crates but its Cargo.toml still says Elastic-2.0.
        let workspace = workspace_with_crate("crate-a", "crates/crate-a");
        let fs = FakeFileOps::with_files([
            ("/ws/LICENSE", "Elastic License 2.0 text"),
            (
                "/ws/Cargo.toml",
                "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
            ),
            ("/ws/crates/crate-a/LICENSE", "Elastic License 2.0 text"),
            (
                "/ws/crates/crate-a/Cargo.toml",
                "[package]\nname = \"crate-a\"\nlicense = { workspace = true }\n",
            ),
        ]);
        let mit_crates = ["crate-a".to_string()];
        let err = validate_licenses(
            &["crate-a"],
            &workspace,
            Path::new("/ws"),
            "Elastic-2.0",
            &mit_crates,
            &fs,
        )
        .unwrap_err();
        assert!(err.to_string().contains("crate-a"));
        assert!(err.to_string().contains("MIT"));
    }

    #[test]
    fn fails_when_mit_crate_not_allow_listed() {
        // crate-a is MIT but was never added to mit_crates.
        let workspace = workspace_with_crate("crate-a", "crates/crate-a");
        let fs = FakeFileOps::with_files([
            ("/ws/LICENSE", "Elastic License 2.0 text"),
            (
                "/ws/Cargo.toml",
                "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
            ),
            ("/ws/crates/crate-a/LICENSE", "MIT text"),
            (
                "/ws/crates/crate-a/Cargo.toml",
                "[package]\nname = \"crate-a\"\nlicense = \"MIT\"\n",
            ),
        ]);
        let err = validate_licenses(
            &["crate-a"],
            &workspace,
            Path::new("/ws"),
            "Elastic-2.0",
            &[],
            &fs,
        )
        .unwrap_err();
        assert!(err.to_string().contains("crate-a"));
        assert!(err.to_string().contains("MIT"));
    }

    #[test]
    fn crate_outside_the_workspace_inherits_the_workspace_license() {
        let workspace = workspace_with_crate("crate-a", "crates/crate-a");
        let fs = FakeFileOps::with_files([
            ("/ws/LICENSE", "Elastic License 2.0 text"),
            (
                "/ws/Cargo.toml",
                "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
            ),
        ]);
        assert!(
            validate_licenses(
                &["crate-b"],
                &workspace,
                Path::new("/ws"),
                "Elastic-2.0",
                &[],
                &fs
            )
            .is_ok()
        );
    }

    #[test]
    fn crate_without_a_license_field_inherits_the_workspace_license() {
        let workspace = workspace_with_crate("crate-a", "crates/crate-a");
        let fs = FakeFileOps::with_files([
            ("/ws/LICENSE", "Elastic License 2.0 text"),
            (
                "/ws/Cargo.toml",
                "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
            ),
            ("/ws/crates/crate-a/LICENSE", "Elastic License 2.0 text"),
            (
                "/ws/crates/crate-a/Cargo.toml",
                "[package]\nname = \"crate-a\"\n",
            ),
        ]);
        assert!(
            validate_licenses(
                &["crate-a"],
                &workspace,
                Path::new("/ws"),
                "Elastic-2.0",
                &[],
                &fs
            )
            .is_ok()
        );
    }

    #[test]
    fn fails_when_workspace_declares_no_license() {
        let workspace = workspace_with_crate("crate-a", "crates/crate-a");
        let fs = FakeFileOps::with_files([
            ("/ws/LICENSE", "Elastic License 2.0 text"),
            ("/ws/Cargo.toml", "[workspace]\nmembers = []\n"),
        ]);
        let err = validate_licenses(
            &["crate-a"],
            &workspace,
            Path::new("/ws"),
            "Elastic-2.0",
            &[],
            &fs,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("No [workspace.package] license"), "got: {err}");
    }
}
