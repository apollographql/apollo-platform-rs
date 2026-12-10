//! Publish crates to cargo registry
//!
//! This command publishes crates to a cargo registry after tags have been pushed.

use crate::cmd::release::manifest::{ManifestEntry, ReleaseManifest};
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::services::{CargoOps, Context};
use crate::support::config::{
    ReleaseConfig, read_crates_io_license, read_crates_io_mit_crates, read_crates_io_owner,
};
use crate::support::license::validate_licenses;
use crate::support::self_dependency::validate_no_self_dependencies;
use crate::version::ResolvedPublish;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::Result;

/// Publish crates to cargo registry
///
/// This command publishes crates to a cargo registry. It should be run after
/// `release tag --push` has successfully pushed the git tags.
///
/// Only applicable for `registry` or `crates-io` publish strategies.
#[derive(Args)]
pub(crate) struct CratesPublishCmd {
    /// Release branch name (optional, detected from current checkout)
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without making changes
    #[arg(long)]
    pub dry_run: bool,
}

impl CratesPublishCmd {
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
        let primary_crate = manifest.primary_crate;
        validate_no_self_dependencies(&*ctx.metadata)?;
        let workspace = Workspace::load_from_metadata(ctx)?;
        let releases = checked_out_versions(&manifest.releases, &workspace)?;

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
                        let names: Vec<&str> = releases.iter().map(|e| e.name.as_str()).collect();
                        validate_licenses(
                            &names,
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

/// The manifest's crates at the versions `cargo publish` will upload.
///
/// The manifest records final versions, but an RC branch's Cargo.toml carries
/// `X.Y.Z-rc.N`, which is what actually gets published.
fn checked_out_versions(
    releases: &[ManifestEntry],
    workspace: &Workspace,
) -> Result<Vec<ManifestEntry>> {
    releases
        .iter()
        .map(|entry| {
            let crate_info = workspace.get_crate(&entry.name).ok_or_else(|| {
                miette::miette!(
                    "Crate '{}' from .release.json is not in the workspace",
                    entry.name
                )
            })?;
            Ok(ManifestEntry {
                name: entry.name.clone(),
                version: crate_info.version.to_string(),
            })
        })
        .collect()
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
        if is_new_crate
            && let Some(o) = owner
            && !cargo
                .list_owners(&entry.name)?
                .iter()
                .any(|existing| existing == o)
        {
            cargo.add_owner(&entry.name, o)?;
        }
        println!("    {}", "Done".green());
    }
    Ok(())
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

    fn config_toml_crates_io() -> &'static str {
        "version = 1\n[strategy]\npublish = \"crates-io\"\n"
    }

    fn config_toml_registry() -> &'static str {
        "version = 1\n[strategy]\npublish = \"registry\"\n"
    }

    const MANIFEST_JSON: &str = r#"{"branch":"release/my-crate@0.2.0","primary_crate":"my-crate","version":"0.2.0","releases":[{"name":"my-crate","version":"0.2.0"}]}"#;

    /// Build a Context wired up for crates-publish tests.
    fn test_context(
        cargo: FakeCargoOps,
        config_toml: &str,
        publish_config: PublishConfig,
    ) -> Context {
        let git = FakeGitOps::new().with_current_branch("release/my-crate@0.2.0");

        let fs = FakeFileOps::with_files([
            ("/test/workspace/.build-tools/config.toml", config_toml),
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
    fn test_publish_to_crates_io_skips_owner_already_present() {
        let releases = entries(&[("crate-a", "0.1.0")]);
        let cargo = FakeCargoOps::new().with_owners(
            "crate-a",
            vec!["someone".to_string(), "github:org:team".to_string()],
        );
        publish_to_crates_io(&releases, &cargo, Some("github:org:team")).unwrap();

        assert!(
            cargo.owners_added().is_empty(),
            "owner already on the crate should not be added again"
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
    // CratesPublishCmd::run — error paths and dry-run via the full context

    #[test]
    fn test_run_crates_io_dry_run_succeeds() {
        let ctx = test_context(
            FakeCargoOps::new(),
            config_toml_crates_io(),
            PublishConfig {
                strategy: Some(PublishStrategy::CratesIo),
                ..Default::default()
            },
        );

        let cmd = CratesPublishCmd {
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
            config_toml_registry(),
            PublishConfig {
                strategy: Some(PublishStrategy::Registry),
                registry_name: Some("my-registry".to_string()),
            },
        );

        let cmd = CratesPublishCmd {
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
            config_toml_crates_io(),
            PublishConfig {
                strategy: Some(PublishStrategy::CratesIo),
                ..Default::default()
            },
        );

        let cmd = CratesPublishCmd {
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
        let fs = FakeFileOps::with_files([(
            "/test/workspace/.build-tools/config.toml",
            config_toml_crates_io(),
        )]);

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

        let cmd = CratesPublishCmd {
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

    // -------------------------------------------------------------------------
    // CratesPublishCmd::run — the crates.io path, which validates before publishing

    /// Context for a real (non-dry-run) crates.io publish of `my-crate`.
    fn crates_io_context(cargo: FakeCargoOps, extra_files: Vec<(&str, &str)>) -> Context {
        let git = FakeGitOps::new().with_current_branch("release/my-crate@0.2.0");

        let mut files = vec![
            (
                "/test/workspace/.build-tools/config.toml",
                "version = 1\n[strategy]\npublish = \"crates-io\"\n\n[crates_io]\nlicense = \"Elastic-2.0\"\n",
            ),
            ("/test/workspace/.release.json", MANIFEST_JSON),
            ("/test/workspace/LICENSE", "Elastic License 2.0 text"),
            (
                "/test/workspace/Cargo.toml",
                "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
            ),
            (
                "/test/workspace/crates/my-crate/Cargo.toml",
                "[package]\nname = \"my-crate\"\nlicense = { workspace = true }\n",
            ),
        ];
        files.extend(extra_files);

        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("my-crate", "crates/my-crate").with_version("0.2.0"));

        let mut ctx = Context::test_with_all_fakes(
            git,
            cargo,
            FakeGithubOps::new(),
            FakeFileOps::with_files(files),
            metadata,
            FakeSemverOps::new(),
        );
        ctx.publish = PublishConfig {
            strategy: Some(PublishStrategy::CratesIo),
            ..Default::default()
        };
        ctx
    }

    fn publish_cmd() -> CratesPublishCmd {
        CratesPublishCmd {
            branch: Some("release/my-crate@0.2.0".to_string()),
            dry_run: false,
        }
    }

    #[test]
    fn test_run_crates_io_publishes_when_licenses_are_valid() {
        let cargo = FakeCargoOps::new();
        let cargo_ref = cargo.clone();
        let ctx = crates_io_context(
            cargo,
            vec![(
                "/test/workspace/crates/my-crate/LICENSE",
                "Elastic License 2.0 text",
            )],
        );

        publish_cmd().run(&ctx).unwrap();

        assert_eq!(cargo_ref.published_crates_io(), vec!["my-crate"]);
    }

    #[test]
    fn test_run_crates_io_publishes_nothing_when_a_license_is_missing() {
        let cargo = FakeCargoOps::new();
        let cargo_ref = cargo.clone();
        let ctx = crates_io_context(cargo, vec![]);

        let err = publish_cmd().run(&ctx).unwrap_err().to_string();
        assert!(err.contains("crates/my-crate/LICENSE"), "got: {err}");
        assert!(
            cargo_ref.published_crates_io().is_empty(),
            "licenses are validated before the first crate is published"
        );
    }

    /// Context for publishing `my-crate` from an RC branch, whose Cargo.toml
    /// carries `0.2.0-rc.1` while `.release.json` records `0.2.0`.
    fn rc_context(cargo: FakeCargoOps) -> Context {
        let mut ctx = crates_io_context(
            cargo,
            vec![(
                "/test/workspace/crates/my-crate/LICENSE",
                "Elastic License 2.0 text",
            )],
        );
        ctx.metadata = Box::new(FakeMetadataOps::new().with_crate(
            CrateMeta::library("my-crate", "crates/my-crate").with_version("0.2.0-rc.1"),
        ));
        ctx
    }

    #[test]
    fn test_run_publishes_rc_when_only_its_final_version_exists() {
        let cargo =
            FakeCargoOps::new().with_crates_io_search_results("my-crate", vec!["0.2.0".into()]);
        let cargo_ref = cargo.clone();

        publish_cmd().run(&rc_context(cargo)).unwrap();

        assert_eq!(cargo_ref.published_crates_io(), vec!["my-crate"]);
    }

    #[test]
    fn test_run_skips_rc_already_on_crates_io() {
        let cargo = FakeCargoOps::new()
            .with_crates_io_search_results("my-crate", vec!["0.2.0-rc.1".into()]);
        let cargo_ref = cargo.clone();

        publish_cmd().run(&rc_context(cargo)).unwrap();

        assert!(cargo_ref.published_crates_io().is_empty());
    }

    #[test]
    fn test_run_publishes_nothing_when_a_crate_depends_on_itself() {
        let cargo = FakeCargoOps::new();
        let cargo_ref = cargo.clone();
        let mut ctx = crates_io_context(
            cargo,
            vec![(
                "/test/workspace/crates/my-crate/LICENSE",
                "Elastic License 2.0 text",
            )],
        );
        ctx.metadata = Box::new(
            FakeMetadataOps::new().with_crate(
                CrateMeta::library("my-crate", "crates/my-crate")
                    .with_version("0.2.0")
                    .with_self_dependency("dev-dependencies"),
            ),
        );

        let err = publish_cmd().run(&ctx).unwrap_err().to_string();
        assert!(err.contains("my-crate lists itself"), "got: {err}");
        assert!(cargo_ref.published_crates_io().is_empty());
    }
}
