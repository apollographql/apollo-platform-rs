//! Publish crates to cargo registry
//!
//! This command publishes crates to a cargo registry after tags have been pushed.

use crate::cmd::release::manifest::{ManifestEntry, ReleaseManifest};
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::services::{CargoOps, Context, FileOps};
use crate::support::config::{
    ReleaseConfig, read_crates_io_license, read_crates_io_mit_crates, read_crates_io_owner,
};
use crate::version::ResolvedPublish;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{IntoDiagnostic, Result};
use std::path::Path;

/// Publish crates to cargo registry
///
/// This command publishes crates to a cargo registry. It should be run after
/// `release tag --push` has successfully pushed the git tags.
///
/// Only applicable for `registry` or `crates-io` publish strategies.
#[derive(Args)]
pub(crate) struct CargoPublishCmd {
    /// Release branch name (optional, detected from current checkout)
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without making changes
    #[arg(long)]
    pub dry_run: bool,
}

impl CargoPublishCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();

        // Load release configuration
        let config = ReleaseConfig::load(workspace_root, &ctx.publish, &*ctx.fs)?;
        let publish = config.publish().clone();

        // Get branch from argument or detect from current checkout
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => ctx.git.current_branch()?,
        };

        let branch_name = ReleaseBranchInfo::from_any_branch(&branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?
            .branch_name;

        let manifest = ReleaseManifest::read(ctx)?
            .ok_or_else(|| miette::miette!("No .release.json found on branch '{}'", branch_name))?;
        let releases = manifest.releases;
        let primary_crate = manifest.primary_crate;
        let workspace = Workspace::load_from_metadata(ctx)?;

        print_plan(&primary_crate, &releases, &workspace);

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Would publish the following crates:".yellow()
            );
            for entry in &releases {
                println!("  {} v{}", entry.name.cyan(), entry.version);
            }
        } else {
            match &publish {
                ResolvedPublish::CratesIo => {
                    if let Some(default_license) = read_crates_io_license(workspace_root, &*ctx.fs)?
                    {
                        let mit_crates = read_crates_io_mit_crates(workspace_root, &*ctx.fs)?;
                        validate_licenses(
                            &releases,
                            &workspace,
                            workspace_root,
                            &default_license,
                            &mit_crates,
                            &*ctx.fs,
                        )?;
                    }
                    println!("{}", "Publishing crates to crates.io:".bold());
                    let owner = read_crates_io_owner(workspace_root, &*ctx.fs)?;
                    publish_to_crates_io(&releases, &*ctx.cargo, owner.as_deref())?;
                }
                ResolvedPublish::Registry { name } => {
                    println!("{}", "Publishing crates to registry:".bold());
                    publish_to_registry(&releases, &*ctx.cargo, name)?;
                }
            }
        }

        println!();
        if self.dry_run {
            println!("{}", "[dry-run] No crates were published.".yellow());
        } else {
            println!("{}", "Crates published successfully!".green().bold());
        }

        Ok(())
    }
}

fn print_plan(primary_crate: &str, releases: &[ManifestEntry], workspace: &Workspace) {
    let release_set: std::collections::HashSet<_> =
        releases.iter().map(|e| e.name.as_str()).collect();

    println!("{}", "Release Plan:".bold());
    println!("  Primary crate: {}", primary_crate.cyan());
    println!("  Crates to publish: {}", releases.len());
    println!();

    println!("{}", "Publish order (dependencies first):".bold());
    for (i, entry) in releases.iter().enumerate() {
        let crate_info = workspace.get_crate(&entry.name);
        let deps_in_release: Vec<_> = crate_info
            .map(|info| {
                info.internal_deps
                    .keys()
                    .filter(|dep| release_set.contains(dep.as_str()))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();

        if deps_in_release.is_empty() {
            println!(
                "  {}. {} v{} (no deps in release)",
                i + 1,
                entry.name.cyan(),
                entry.version
            );
        } else {
            println!(
                "  {}. {} v{} (depends on: {})",
                i + 1,
                entry.name.cyan(),
                entry.version,
                deps_in_release.join(", ").dimmed()
            );
        }
    }
    println!();
}

fn publish_to_crates_io(
    releases: &[ManifestEntry],
    cargo: &dyn CargoOps,
    owner: Option<&str>,
) -> Result<()> {
    for entry in releases {
        let published_versions = cargo.search_crates_io(&entry.name)?;
        if published_versions.iter().any(|v| v == &entry.version) {
            println!(
                "  {} v{} already on crates.io, skipping",
                entry.name.cyan(),
                entry.version
            );
            continue;
        }
        let is_new_crate = published_versions.is_empty();
        println!("  Publishing {} v{}...", entry.name.cyan(), entry.version);
        cargo.publish_crates_io(&entry.name, false)?;
        if is_new_crate && let Some(o) = owner {
            cargo.add_owner(&entry.name, o)?;
        }
        println!("    {}", "Done".green());
    }
    Ok(())
}

/// Check that the workspace `LICENSE` file is present and every crate being
/// published has an effective license matching `default_license`, unless the
/// crate is named in `mit_crates`, in which case it must be `"MIT"`. Also
/// checks each crate's own `LICENSE` file exists at the crate root.
fn validate_licenses(
    releases: &[ManifestEntry],
    workspace: &Workspace,
    workspace_root: &Path,
    default_license: &str,
    mit_crates: &[String],
    fs: &dyn FileOps,
) -> Result<()> {
    // LICENSE file must exist at workspace root.
    let license_file = workspace_root.join("LICENSE");
    if !fs.exists(&license_file) {
        return Err(miette::miette!(
            "LICENSE file not found at {}",
            license_file.display()
        ));
    }

    // Read the workspace-level license once (used when a crate inherits it).
    let workspace_cargo_toml = workspace_root.join("Cargo.toml");
    let workspace_license = effective_workspace_license(&workspace_cargo_toml, fs)?;

    for entry in releases {
        let crate_license = if let Some(info) = workspace.get_crate(&entry.name) {
            let crate_root = workspace_root.join(&info.path);

            let crate_license_file = crate_root.join("LICENSE");
            if !fs.exists(&crate_license_file) {
                return Err(miette::miette!(
                    "LICENSE file not found at {}",
                    crate_license_file.display()
                ));
            }

            let crate_toml = crate_root.join("Cargo.toml");
            effective_crate_license(&crate_toml, &workspace_license, fs)?
        } else {
            workspace_license.clone()
        };

        let expected = if mit_crates.iter().any(|c| c == &entry.name) {
            "MIT"
        } else {
            default_license
        };

        if crate_license != expected {
            return Err(miette::miette!(
                "crate {} has license {:?} but .release.toml expects {:?}",
                entry.name,
                crate_license,
                expected
            ));
        }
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

fn publish_to_registry(
    releases: &[ManifestEntry],
    cargo: &dyn CargoOps,
    registry: &str,
) -> Result<()> {
    for entry in releases {
        println!("  Publishing {} v{}...", entry.name.cyan(), entry.version);
        cargo.publish(&entry.name, registry, false)?;
        println!("    {}", "Done".green());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PublishStrategy;
    use crate::cmd::release::manifest::ManifestEntry;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };
    use crate::services::{CrateMeta, PublishConfig};

    fn release_toml_crates_io() -> &'static str {
        "[strategy]\npublish = \"crates-io\"\n"
    }

    fn release_toml_registry() -> &'static str {
        "[strategy]\npublish = \"registry\"\n"
    }

    const MANIFEST_JSON: &str = r#"{"branch":"release/my-crate@0.2.0","primary_crate":"my-crate","version":"0.2.0","releases":[{"name":"my-crate","version":"0.2.0"}]}"#;

    /// Build a Context wired up for cargo-publish tests.
    fn test_context(
        cargo: FakeCargoOps,
        release_toml: &str,
        publish_config: PublishConfig,
    ) -> Context {
        let git = FakeGitOps::new().with_current_branch("release/my-crate@0.2.0");

        let fs = FakeFileOps::with_files([
            ("/test/workspace/.release.toml", release_toml),
            ("/test/workspace/.release.json", MANIFEST_JSON),
        ]);

        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("my-crate", "crates/my-crate").with_version("0.2.0"));

        let mut ctx = Context::test_with_all_fakes(
            git,
            cargo,
            FakeGithubOps::new(),
            fs,
            metadata,
            FakeSemverOps::new(),
        );
        ctx.publish = publish_config;
        ctx
    }

    fn entries(pairs: &[(&str, &str)]) -> Vec<ManifestEntry> {
        pairs
            .iter()
            .map(|(name, version)| ManifestEntry {
                name: name.to_string(),
                version: version.to_string(),
            })
            .collect()
    }

    // -------------------------------------------------------------------------
    // publish_to_crates_io

    #[test]
    fn test_publish_to_crates_io_publishes_all_releases() {
        let releases = entries(&[("crate-a", "0.2.0"), ("crate-b", "0.2.0")]);
        let cargo = FakeCargoOps::new();
        publish_to_crates_io(&releases, &cargo, None).unwrap();

        assert_eq!(
            cargo.published_crates_io(),
            vec!["crate-a", "crate-b"],
            "all crates should be published to crates.io in order"
        );
        assert!(
            cargo.published_registry().is_empty(),
            "no crates should be published to a private registry"
        );
    }

    #[test]
    fn test_publish_to_crates_io_skips_already_published() {
        let releases = entries(&[("crate-a", "0.2.0"), ("crate-b", "0.2.0")]);
        let cargo =
            FakeCargoOps::new().with_crates_io_search_results("crate-a", vec!["0.2.0".to_string()]);
        publish_to_crates_io(&releases, &cargo, None).unwrap();

        assert_eq!(
            cargo.published_crates_io(),
            vec!["crate-b"],
            "already-published crate should be skipped"
        );
    }

    #[test]
    fn test_publish_to_crates_io_adds_owner_for_new_crate() {
        let releases = entries(&[("crate-a", "0.1.0")]);
        let cargo = FakeCargoOps::new();
        publish_to_crates_io(&releases, &cargo, Some("github:org:team")).unwrap();

        assert_eq!(cargo.published_crates_io(), vec!["crate-a"]);
        assert_eq!(
            cargo.owners_added(),
            vec![("crate-a".to_string(), "github:org:team".to_string())],
            "owner should be assigned when publishing a brand-new crate"
        );
    }

    #[test]
    fn test_publish_to_crates_io_no_owner_for_existing_crate_new_version() {
        let releases = entries(&[("crate-a", "0.2.0")]);
        let cargo =
            FakeCargoOps::new().with_crates_io_search_results("crate-a", vec!["0.1.0".to_string()]);
        publish_to_crates_io(&releases, &cargo, Some("github:org:team")).unwrap();

        assert_eq!(cargo.published_crates_io(), vec!["crate-a"]);
        assert!(
            cargo.owners_added().is_empty(),
            "owner should not be re-assigned when crate already exists on crates.io"
        );
    }

    #[test]
    fn test_publish_to_crates_io_no_owner_when_none_configured() {
        let releases = entries(&[("crate-a", "0.1.0")]);
        let cargo = FakeCargoOps::new();
        publish_to_crates_io(&releases, &cargo, None).unwrap();

        assert_eq!(cargo.published_crates_io(), vec!["crate-a"]);
        assert!(
            cargo.owners_added().is_empty(),
            "no owner call when owner is not configured"
        );
    }

    #[test]
    fn test_publish_to_registry_publishes_all_releases() {
        let releases = entries(&[("crate-a", "0.2.0"), ("crate-b", "0.2.0")]);
        let cargo = FakeCargoOps::new();
        publish_to_registry(&releases, &cargo, "my-private-registry").unwrap();

        assert_eq!(
            cargo.published_registry(),
            vec![
                ("crate-a".to_string(), "my-private-registry".to_string()),
                ("crate-b".to_string(), "my-private-registry".to_string()),
            ],
            "all crates should be published to the named registry in order"
        );
        assert!(
            cargo.published_crates_io().is_empty(),
            "no crates should be published to crates.io"
        );
    }

    // -------------------------------------------------------------------------
    // validate_licenses

    fn workspace_with_crate(name: &str, path: &str) -> Workspace {
        use crate::workspace::{CrateInfo, Workspace};
        Workspace::from_crates(
            "https://github.com/test/repo",
            vec![CrateInfo::new(name, semver::Version::new(0, 2, 0), path)],
        )
    }

    #[test]
    fn test_validate_licenses_passes_when_all_match() {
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
        let releases = entries(&[("crate-a", "0.2.0")]);
        assert!(
            validate_licenses(
                &releases,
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
    fn test_validate_licenses_fails_when_workspace_license_file_missing() {
        let workspace = workspace_with_crate("crate-a", "crates/crate-a");
        let fs = FakeFileOps::with_files([(
            "/ws/Cargo.toml",
            "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
        )]);
        let releases = entries(&[("crate-a", "0.2.0")]);
        let err = validate_licenses(
            &releases,
            &workspace,
            Path::new("/ws"),
            "Elastic-2.0",
            &[],
            &fs,
        )
        .unwrap_err();
        assert!(err.to_string().contains("LICENSE file not found"));
    }

    #[test]
    fn test_validate_licenses_fails_when_crate_license_file_missing() {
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
        let releases = entries(&[("crate-a", "0.2.0")]);
        let err = validate_licenses(
            &releases,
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
    fn test_validate_licenses_fails_when_crate_license_mismatches() {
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
        let releases = entries(&[("crate-a", "0.2.0")]);
        let err = validate_licenses(
            &releases,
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
    fn test_validate_licenses_workspace_inheritance_counts_as_match() {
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
        let releases = entries(&[("crate-a", "0.2.0")]);
        assert!(
            validate_licenses(
                &releases,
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
    fn test_validate_licenses_passes_for_mit_crate_in_allow_list() {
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
        let releases = entries(&[("crate-a", "0.2.0")]);
        let mit_crates = ["crate-a".to_string()];
        assert!(
            validate_licenses(
                &releases,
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
    fn test_validate_licenses_fails_when_allow_listed_crate_not_mit() {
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
        let releases = entries(&[("crate-a", "0.2.0")]);
        let mit_crates = ["crate-a".to_string()];
        let err = validate_licenses(
            &releases,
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
    fn test_validate_licenses_fails_when_mit_crate_not_allow_listed() {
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
        let releases = entries(&[("crate-a", "0.2.0")]);
        let err = validate_licenses(
            &releases,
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

    // -------------------------------------------------------------------------
    // CargoPublishCmd::run — error paths and dry-run via the full context

    #[test]
    fn test_run_crates_io_dry_run_succeeds() {
        let ctx = test_context(
            FakeCargoOps::new(),
            release_toml_crates_io(),
            PublishConfig {
                strategy: Some(PublishStrategy::CratesIo),
                ..Default::default()
            },
        );

        let cmd = CargoPublishCmd {
            branch: Some("release/my-crate@0.2.0".to_string()),
            dry_run: true,
        };

        assert!(
            cmd.run(&ctx).is_ok(),
            "dry-run with crates-io should succeed"
        );
    }

    #[test]
    fn test_run_registry_dry_run_succeeds() {
        let ctx = test_context(
            FakeCargoOps::new(),
            release_toml_registry(),
            PublishConfig {
                strategy: Some(PublishStrategy::Registry),
                registry_name: Some("my-registry".to_string()),
            },
        );

        let cmd = CargoPublishCmd {
            branch: Some("release/my-crate@0.2.0".to_string()),
            dry_run: true,
        };

        assert!(
            cmd.run(&ctx).is_ok(),
            "dry-run with registry strategy should succeed"
        );
    }

    #[test]
    fn test_run_invalid_branch_name_fails() {
        let ctx = test_context(
            FakeCargoOps::new(),
            release_toml_crates_io(),
            PublishConfig {
                strategy: Some(PublishStrategy::CratesIo),
                ..Default::default()
            },
        );

        let cmd = CargoPublishCmd {
            branch: Some("not-a-release-branch".to_string()),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Invalid release branch"),
            "error should mention invalid branch name"
        );
    }

    #[test]
    fn test_run_no_manifest_fails() {
        let git = FakeGitOps::new().with_current_branch("release/my-crate@0.2.0");
        let fs =
            FakeFileOps::with_files([("/test/workspace/.release.toml", release_toml_crates_io())]);

        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("my-crate", "crates/my-crate").with_version("0.2.0"));

        let mut ctx = Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            metadata,
            FakeSemverOps::new(),
        );
        ctx.publish = PublishConfig {
            strategy: Some(PublishStrategy::CratesIo),
            ..Default::default()
        };

        let cmd = CargoPublishCmd {
            branch: Some("release/my-crate@0.2.0".to_string()),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(
            result.unwrap_err().to_string().contains("No .release.json"),
            "error should mention missing manifest"
        );
    }
}
