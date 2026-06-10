//! Publish all workspace crates to crates.io
//!
//! One-time migration command for moving from a private registry to crates.io.
//! Publishes every publishable workspace crate at its last-tagged version in
//! dependency order, skipping any already present on crates.io.

use crate::services::{Context, FileOps};
use crate::support::config::{read_crates_io_license, read_crates_io_owner};
use crate::support::interactive::is_interactive;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{IntoDiagnostic, Result, bail};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Abstraction over the side-effecting operations performed during migration.
///
/// `LiveMigrateOps` delegates to real git/cargo subprocesses; `DryRunMigrateOps`
/// prints the equivalent shell commands instead of executing them.
trait MigrateOps {
    fn worktree_add(&self, path: &Path, ref_name: &str) -> Result<()>;
    fn worktree_remove(&self, path: &Path) -> Result<()>;
    /// Strip private registry references from `[workspace.dependencies]` and
    /// overwrite `[workspace.package] license` with `license`.
    fn prepare_workspace(&self, workspace_toml: &Path, license: &str) -> Result<()>;
    /// Copy the LICENSE file from `workspace_root` into `worktree`.
    fn copy_license(&self, workspace_root: &Path, worktree: &Path) -> Result<()>;
    fn publish_crates_io(&self, name: &str) -> Result<()>;
    fn publish_crates_io_at_path(&self, manifest_path: &Path) -> Result<()>;
    fn add_owner(&self, crate_name: &str, owner: &str) -> Result<()>;
}

struct LiveMigrateOps<'a>(&'a Context);

impl MigrateOps for LiveMigrateOps<'_> {
    fn worktree_add(&self, path: &Path, ref_name: &str) -> Result<()> {
        self.0.git.worktree_add(path, ref_name)
    }
    fn worktree_remove(&self, path: &Path) -> Result<()> {
        self.0.git.worktree_remove(path)
    }
    fn prepare_workspace(&self, workspace_toml: &Path, license: &str) -> Result<()> {
        prepare_workspace_toml(workspace_toml, license)
    }
    fn copy_license(&self, workspace_root: &Path, worktree: &Path) -> Result<()> {
        let content = self.0.fs.read(&workspace_root.join("LICENSE"))?;
        std::fs::write(worktree.join("LICENSE"), content).into_diagnostic()
    }
    fn publish_crates_io(&self, name: &str) -> Result<()> {
        self.0.cargo.publish_crates_io(name, false)
    }
    fn publish_crates_io_at_path(&self, manifest_path: &Path) -> Result<()> {
        self.0.cargo.publish_crates_io_at_path(manifest_path, false)
    }
    fn add_owner(&self, crate_name: &str, owner: &str) -> Result<()> {
        self.0.cargo.add_owner(crate_name, owner)
    }
}

struct DryRunMigrateOps;

impl MigrateOps for DryRunMigrateOps {
    fn worktree_add(&self, path: &Path, ref_name: &str) -> Result<()> {
        println!(
            "    {}",
            format!("git worktree add --detach {} {}", path.display(), ref_name).dimmed()
        );
        Ok(())
    }
    fn worktree_remove(&self, path: &Path) -> Result<()> {
        println!(
            "    {}",
            format!("git worktree remove --force {}", path.display()).dimmed()
        );
        Ok(())
    }
    fn prepare_workspace(&self, workspace_toml: &Path, license: &str) -> Result<()> {
        println!(
            "    {}",
            format!(
                "# strip registry from [workspace.dependencies] and set license = \"{}\" in {}",
                license,
                workspace_toml.display()
            )
            .dimmed()
        );
        Ok(())
    }
    fn copy_license(&self, workspace_root: &Path, worktree: &Path) -> Result<()> {
        println!(
            "    {}",
            format!(
                "cp {}/LICENSE {}/LICENSE",
                workspace_root.display(),
                worktree.display()
            )
            .dimmed()
        );
        Ok(())
    }
    fn publish_crates_io(&self, name: &str) -> Result<()> {
        println!("    {}", format!("cargo publish -p {}", name).dimmed());
        Ok(())
    }
    fn publish_crates_io_at_path(&self, manifest_path: &Path) -> Result<()> {
        println!(
            "    {}",
            format!(
                "cargo publish --manifest-path {} --allow-dirty",
                manifest_path.display()
            )
            .dimmed()
        );
        Ok(())
    }
    fn add_owner(&self, crate_name: &str, owner: &str) -> Result<()> {
        println!(
            "    {}",
            format!("cargo owner --add {} {}", owner, crate_name).dimmed()
        );
        Ok(())
    }
}

/// Publish all workspace crates to crates.io (migration only)
///
/// Publishes every non-binary, non-internal workspace crate at its last-tagged
/// version in dependency order. Crates whose version is already on crates.io
/// are skipped, so this command is safe to re-run.
///
/// When the current workspace version has moved ahead of the last tag (e.g.
/// main has been bumped since the last private-registry release), the crate is
/// published from a temporary git worktree checked out at that tag. The
/// `registry` field is stripped from workspace dependencies in the worktree
/// before publishing so that the published crate declares plain crates.io deps.
#[derive(Args)]
pub(crate) struct MigrateToCratesIoCmd {
    /// Dry-run mode: show what would be published without publishing
    #[arg(long)]
    pub dry_run: bool,

    /// Start from this crate in topological order, skipping all crates before it
    #[arg(long)]
    pub start_from: Option<String>,

    /// crates.io owner to add after publishing each crate (e.g. github:org:team)
    #[arg(long)]
    pub owner: Option<String>,
}

/// A crate that needs to be published.
struct PublishTarget {
    name: String,
    /// Version that will appear on crates.io (from last tag, or workspace if no tag).
    version: String,
    /// Git tag to check out for publishing, when the workspace has moved ahead of the tag.
    source_tag: Option<String>,
    /// Crate path relative to workspace root, used to locate the manifest in a worktree.
    crate_path: PathBuf,
}

impl MigrateToCratesIoCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode — nothing will be published".yellow()
            );
            println!();
        }

        let workspace_license = read_crates_io_license(ctx.workspace_root(), &*ctx.fs)?
            .map(Ok)
            .unwrap_or_else(|| {
                read_workspace_license(&ctx.workspace_root().join("Cargo.toml"), &*ctx.fs)
            })?;

        // Priority: --owner flag > .release.toml > interactive prompt
        let owner: Option<String> = if let Some(o) = &self.owner {
            Some(o.clone())
        } else {
            let from_file = read_crates_io_owner(ctx.workspace_root(), &*ctx.fs)?;
            if from_file.is_some() {
                from_file
            } else if is_interactive() {
                let o: String = cliclack::input(
                    "crates.io owner to add after publishing (leave blank to skip):",
                )
                .default_input("github:apollographql:runtime-readiness")
                .interact()
                .into_diagnostic()?;
                if o.is_empty() { None } else { Some(o) }
            } else {
                None
            }
        };

        let workspace = Workspace::load_from_metadata(ctx)?;

        // Collect publishable crates: exclude binaries and the demo crate
        let publishable: Vec<&str> = workspace
            .crates
            .keys()
            .filter(|name| {
                workspace
                    .get_crate(name)
                    .is_some_and(|c| !c.is_binary && name.as_str() != "apollo-platform-demo")
            })
            .map(|s| s.as_str())
            .collect();

        if publishable.is_empty() {
            bail!("No publishable crates found in workspace");
        }

        let mut ordered = workspace
            .topological_sort(&publishable)
            .map_err(|e| miette::miette!("Failed to sort crates: {}", e))?;

        if let Some(ref start) = self.start_from {
            let pos = ordered
                .iter()
                .position(|name| name == start)
                .ok_or_else(|| {
                    miette::miette!(
                        "--start-from crate '{}' not found in publishable workspace crates",
                        start
                    )
                })?;
            let skipped = ordered.drain(..pos).collect::<Vec<_>>();
            if !skipped.is_empty() {
                println!(
                    "{}",
                    format!("Skipping {} crate(s) before {}:", skipped.len(), start).dimmed()
                );
                for name in &skipped {
                    println!("  {}", name.dimmed());
                }
                println!();
            }
        }

        println!("{}", "Checking crates.io for existing versions...".bold());
        println!();

        let mut to_publish: Vec<PublishTarget> = Vec::new();
        let mut already_published = Vec::new();

        for name in &ordered {
            let crate_info = workspace.get_crate(name).unwrap();
            let workspace_version = crate_info.version.to_string();

            // Only migrate crates that have been released via the private registry
            // (indicated by a release tag). A crate with no tag has never been
            // published and should not be migrated.
            let Some(tag) = &crate_info.last_tag else {
                continue;
            };
            let check_version = tag
                .rsplit_once('@')
                .map(|(_, v)| v.to_string())
                .unwrap_or_else(|| workspace_version.clone());
            let source_tag = Some(tag.clone());

            let existing = ctx.cargo.search_crates_io(name)?;
            if existing.iter().any(|v| v == &check_version) {
                already_published.push((name.clone(), check_version));
            } else {
                to_publish.push(PublishTarget {
                    name: name.clone(),
                    version: check_version,
                    source_tag,
                    crate_path: crate_info.path.clone(),
                });
            }
        }

        if !already_published.is_empty() {
            println!("{}", "Already on crates.io (skipping):".dimmed());
            for (name, version) in &already_published {
                println!("  {} v{}", name.dimmed(), version.dimmed());
            }
            println!();
        }

        if to_publish.is_empty() {
            println!("{}", "All crates are already on crates.io.".green().bold());
            return Ok(());
        }

        if is_interactive() {
            let needs_pub_set: HashSet<&str> = to_publish.iter().map(|t| t.name.as_str()).collect();
            let version_map: std::collections::HashMap<&str, &str> = to_publish
                .iter()
                .map(|t| (t.name.as_str(), t.version.as_str()))
                .chain(
                    already_published
                        .iter()
                        .map(|(n, v)| (n.as_str(), v.as_str())),
                )
                .collect();
            let mixed = !already_published.is_empty();

            let mut ms = cliclack::multiselect("Select crates to publish:");
            for name in &ordered {
                let Some(&version) = version_map.get(name.as_str()) else {
                    continue;
                };
                let needs = needs_pub_set.contains(name.as_str());
                let label = if mixed && needs {
                    format!("{}  v{}  ·", name, version)
                } else {
                    format!("{}  v{}", name, version)
                };
                let hint = if needs {
                    "needs publishing"
                } else {
                    "already on crates.io"
                };
                ms = ms.item(name.clone(), label, hint);
            }
            let selected: Vec<String> = ms.required(false).interact().into_diagnostic()?;

            // Drop any already-published crates the user may have selected.
            let selected: Vec<String> = selected
                .into_iter()
                .filter(|n| needs_pub_set.contains(n.as_str()))
                .collect();

            let publish_pairs: Vec<(String, String)> = to_publish
                .iter()
                .map(|t| (t.name.clone(), t.version.clone()))
                .collect();
            let (expanded, auto_added) = expand_with_deps(&selected, &publish_pairs, &workspace);
            if !auto_added.is_empty() {
                println!(
                    "{}",
                    format!(
                        "Auto-including {} required {}:",
                        auto_added.len(),
                        if auto_added.len() == 1 {
                            "dependency"
                        } else {
                            "dependencies"
                        }
                    )
                    .dimmed()
                );
                for dep in &auto_added {
                    println!("  {}", dep.dimmed());
                }
                println!();
            }

            let expanded_set: HashSet<String> = expanded.into_iter().collect();
            to_publish.retain(|t| expanded_set.contains(&t.name));

            if to_publish.is_empty() {
                println!("{}", "No crates selected.".yellow());
                return Ok(());
            }

            println!("{}", "Will publish:".bold());
            for target in &to_publish {
                println!("  {} v{}", target.name.cyan(), target.version);
            }
            println!();

            if !self.dry_run {
                let confirmed = cliclack::confirm(format!(
                    "Publish {} crate{}?",
                    to_publish.len(),
                    if to_publish.len() == 1 { "" } else { "s" }
                ))
                .interact()
                .into_diagnostic()?;

                if !confirmed {
                    println!("{}", "Aborted.".yellow());
                    return Ok(());
                }
            }
        } else {
            println!("{}", "To publish:".bold());
            for target in &to_publish {
                let tag_note = if target.source_tag.is_some() {
                    " (from tag)".dimmed().to_string()
                } else {
                    String::new()
                };
                println!("  {} v{}{}", target.name.cyan(), target.version, tag_note);
            }
            println!();
        }

        if to_publish.is_empty() {
            println!("{}", "No crates selected.".yellow());
            return Ok(());
        }

        let ops: Box<dyn MigrateOps> = if self.dry_run {
            Box::new(DryRunMigrateOps)
        } else {
            Box::new(LiveMigrateOps(ctx))
        };

        println!(
            "{}",
            if self.dry_run {
                "Would run (in order):"
            } else {
                "Publishing..."
            }
            .bold()
        );

        for target in &to_publish {
            if self.dry_run {
                println!();
                println!("  {} v{}", target.name.cyan().bold(), target.version);
            } else {
                print!("  {} v{}... ", target.name.cyan(), target.version);
            }
            match &target.source_tag {
                Some(tag) => publish_from_tag(
                    &*ops,
                    &target.name,
                    tag,
                    &target.crate_path,
                    &workspace_license,
                    ctx.workspace_root(),
                )?,
                None => ops.publish_crates_io(&target.name)?,
            }
            if let Some(ref o) = owner {
                ops.add_owner(&target.name, o)?;
            }
            if !self.dry_run {
                println!("{}", "done".green());
            }
        }

        println!();
        if self.dry_run {
            println!("{}", "Dry run complete — nothing was published.".yellow());
        } else {
            println!("{}", "Migration complete.".green().bold());
        }

        Ok(())
    }
}

/// Publish a crate at the version captured in `tag` by creating a temporary
/// git worktree, preparing the workspace (stripping private registry references
/// and updating the license to `license`), then running `cargo publish`.
fn publish_from_tag(
    ops: &dyn MigrateOps,
    crate_name: &str,
    tag: &str,
    crate_path: &Path,
    license: &str,
    workspace_root: &Path,
) -> Result<()> {
    let worktree = std::env::temp_dir().join(format!(
        "apollo-migrate-{}-{}-{:?}",
        crate_name,
        std::process::id(),
        std::thread::current().id(),
    ));

    ops.worktree_add(&worktree, tag)?;
    ops.copy_license(workspace_root, &worktree)?;
    ops.prepare_workspace(&worktree.join("Cargo.toml"), license)?;

    let manifest_path = worktree.join(crate_path).join("Cargo.toml");
    let result = ops.publish_crates_io_at_path(&manifest_path);

    // Always remove the worktree even if publish failed.
    let _ = ops.worktree_remove(&worktree);

    result
}

/// Read the `license` field from `[workspace.package]` in a workspace
/// `Cargo.toml`. Returns an error if the field is absent.
fn read_workspace_license(workspace_toml: &Path, fs: &dyn FileOps) -> Result<String> {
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

/// Prepare the workspace `Cargo.toml` in a worktree for publishing to crates.io:
/// - Remove `registry = "..."` from path-based `[workspace.dependencies]` entries.
/// - Overwrite `[workspace.package] license` with `license` so old tags that
///   carried a stale license value publish with the current one.
fn prepare_workspace_toml(workspace_toml: &Path, license: &str) -> Result<()> {
    let content = std::fs::read_to_string(workspace_toml).into_diagnostic()?;
    let mut doc: toml_edit::DocumentMut = content.parse().into_diagnostic()?;

    if let Some(workspace) = doc.get_mut("workspace") {
        // Strip registry from path-based workspace deps.
        if let Some(deps) = workspace.get_mut("dependencies")
            && let Some(deps_table) = deps.as_table_mut()
        {
            for (_, dep_value) in deps_table.iter_mut() {
                if dep_value.get("path").is_none() {
                    continue;
                }
                if let Some(inline) = dep_value.as_inline_table_mut() {
                    inline.remove("registry");
                } else if let Some(table) = dep_value.as_table_mut() {
                    table.remove("registry");
                }
            }
        }

        // Overwrite the workspace-level license with the current value.
        if let Some(pkg) = workspace.get_mut("package")
            && let Some(table) = pkg.as_table_mut()
        {
            table.insert("license", toml_edit::value(license));
        }
    }

    std::fs::write(workspace_toml, doc.to_string()).into_diagnostic()?;
    Ok(())
}

/// Expand a crate selection to include all transitive internal dependencies
/// that are in the `to_publish` set but were not explicitly selected.
///
/// Returns `(full_selection, auto_added)`.
fn expand_with_deps(
    selected: &[String],
    to_publish: &[(String, String)],
    workspace: &Workspace,
) -> (Vec<String>, Vec<String>) {
    let publish_names: HashSet<&str> = to_publish.iter().map(|(n, _)| n.as_str()).collect();
    let mut expanded: HashSet<String> = selected.iter().cloned().collect();

    loop {
        let before = expanded.len();
        let current: Vec<String> = expanded.iter().cloned().collect();
        for name in &current {
            if let Some(info) = workspace.get_crate(name) {
                for dep_name in info.internal_deps.keys() {
                    if publish_names.contains(dep_name.as_str()) {
                        expanded.insert(dep_name.clone());
                    }
                }
            }
        }
        if expanded.len() == before {
            break;
        }
    }

    let mut auto_added: Vec<String> = expanded
        .iter()
        .filter(|n| !selected.iter().any(|s| s == *n))
        .cloned()
        .collect();
    auto_added.sort();

    let expanded_vec: Vec<String> = expanded.into_iter().collect();
    (expanded_vec, auto_added)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };
    use crate::services::{Context, CrateMeta};

    const WORKSPACE_CARGO_TOML: &str = "[workspace.package]\nlicense = \"Elastic-2.0\"\n";
    const RELEASE_TOML: &str = "[crates_io]\nlicense = \"Elastic-2.0\"\n";
    const LICENSE: &str = "Elastic License 2.0\n";

    /// Build a test context, automatically seeding `name@version` git tags for
    /// every crate in `metadata` so they pass the "has been released" gate.
    fn test_context(cargo: FakeCargoOps, metadata: FakeMetadataOps) -> Context {
        let tags: Vec<String> = metadata
            .crates()
            .iter()
            .map(|c| format!("{}@{}", c.name, c.version))
            .collect();
        let git = FakeGitOps::new().with_tags(tags);
        let fs = FakeFileOps::with_files([
            ("/test/workspace/Cargo.toml", WORKSPACE_CARGO_TOML),
            ("/test/workspace/.release.toml", RELEASE_TOML),
            ("/test/workspace/LICENSE", LICENSE),
        ]);
        Context::test_with_all_fakes(
            git,
            cargo,
            FakeGithubOps::new(),
            fs,
            metadata,
            FakeSemverOps::new(),
        )
    }

    fn test_context_with_git(
        cargo: FakeCargoOps,
        metadata: FakeMetadataOps,
        git: FakeGitOps,
    ) -> Context {
        let fs = FakeFileOps::with_files([
            ("/test/workspace/Cargo.toml", WORKSPACE_CARGO_TOML),
            ("/test/workspace/.release.toml", RELEASE_TOML),
            ("/test/workspace/LICENSE", LICENSE),
        ]);
        Context::test_with_all_fakes(
            git,
            cargo,
            FakeGithubOps::new(),
            fs,
            metadata,
            FakeSemverOps::new(),
        )
    }

    fn meta(name: &str, version: &str) -> CrateMeta {
        CrateMeta::library(name, format!("crates/{}", name)).with_version(version)
    }

    #[test]
    fn test_publishes_all_missing_crates_in_order() {
        // crate-b depends on crate-a, so crate-a must be published first
        let metadata = FakeMetadataOps::new()
            .with_crate(meta("crate-a", "0.1.0"))
            .with_crate(meta("crate-b", "0.2.0").with_dep("crate-a"));

        let cargo = FakeCargoOps::new();
        let ctx = test_context(cargo.clone(), metadata);

        let cmd = MigrateToCratesIoCmd {
            dry_run: false,
            owner: None,
            start_from: None,
        };
        cmd.run(&ctx).unwrap();

        assert_eq!(cargo.crates_io_publish_log(), vec!["crate-a", "crate-b"]);
    }

    #[test]
    fn test_adds_owner_after_each_publish() {
        let metadata = FakeMetadataOps::new()
            .with_crate(meta("crate-a", "0.1.0"))
            .with_crate(meta("crate-b", "0.2.0").with_dep("crate-a"));

        let cargo = FakeCargoOps::new();
        let ctx = test_context(cargo.clone(), metadata);

        let cmd = MigrateToCratesIoCmd {
            dry_run: false,
            owner: Some("github:org:team".to_string()),
            start_from: None,
        };
        cmd.run(&ctx).unwrap();

        assert_eq!(cargo.crates_io_publish_log(), vec!["crate-a", "crate-b"]);
        assert_eq!(
            cargo.owners_added(),
            vec![
                ("crate-a".to_string(), "github:org:team".to_string()),
                ("crate-b".to_string(), "github:org:team".to_string()),
            ]
        );
    }

    #[test]
    fn test_no_owner_added_when_owner_not_specified() {
        let metadata = FakeMetadataOps::new().with_crate(meta("crate-a", "0.1.0"));

        let cargo = FakeCargoOps::new();
        let ctx = test_context(cargo.clone(), metadata);

        let cmd = MigrateToCratesIoCmd {
            dry_run: false,
            owner: None,
            start_from: None,
        };
        cmd.run(&ctx).unwrap();

        assert!(cargo.owners_added().is_empty());
    }

    #[test]
    fn test_skips_already_published_crates() {
        let metadata = FakeMetadataOps::new()
            .with_crate(meta("crate-a", "0.1.0"))
            .with_crate(meta("crate-b", "0.2.0"));

        let cargo =
            FakeCargoOps::new().with_crates_io_search_results("crate-a", vec!["0.1.0".to_string()]);
        let ctx = test_context(cargo.clone(), metadata);

        let cmd = MigrateToCratesIoCmd {
            dry_run: false,
            owner: None,
            start_from: None,
        };
        cmd.run(&ctx).unwrap();

        assert_eq!(cargo.crates_io_publish_log(), vec!["crate-b"]);
    }

    #[test]
    fn test_dry_run_publishes_nothing() {
        let metadata = FakeMetadataOps::new()
            .with_crate(meta("crate-a", "0.1.0"))
            .with_crate(meta("crate-b", "0.2.0"));

        let cargo = FakeCargoOps::new();
        let ctx = test_context(cargo.clone(), metadata);

        let cmd = MigrateToCratesIoCmd {
            dry_run: true,
            owner: None,
            start_from: None,
        };
        cmd.run(&ctx).unwrap();

        assert!(cargo.published_crates_io().is_empty());
        assert!(cargo.published_crates_io_at_path().is_empty());
    }

    #[test]
    fn test_start_from_skips_preceding_crates() {
        let metadata = FakeMetadataOps::new()
            .with_crate(meta("crate-a", "0.1.0"))
            .with_crate(meta("crate-b", "0.2.0").with_dep("crate-a"))
            .with_crate(meta("crate-c", "0.3.0").with_dep("crate-b"));

        let cargo = FakeCargoOps::new();
        let ctx = test_context(cargo.clone(), metadata);

        let cmd = MigrateToCratesIoCmd {
            dry_run: false,
            owner: None,
            start_from: Some("crate-b".to_string()),
        };
        cmd.run(&ctx).unwrap();

        let published = cargo.crates_io_publish_log();
        assert!(!published.contains(&"crate-a".to_string()));
        assert_eq!(published, vec!["crate-b", "crate-c"]);
    }

    #[test]
    fn test_start_from_unknown_crate_errors() {
        let metadata = FakeMetadataOps::new().with_crate(meta("crate-a", "0.1.0"));

        let cargo = FakeCargoOps::new();
        let ctx = test_context(cargo, metadata);

        let cmd = MigrateToCratesIoCmd {
            dry_run: false,
            owner: None,
            start_from: Some("no-such-crate".to_string()),
        };
        assert!(cmd.run(&ctx).is_err());
    }

    #[test]
    fn test_all_already_published_is_noop() {
        let metadata = FakeMetadataOps::new().with_crate(meta("crate-a", "0.1.0"));

        let cargo =
            FakeCargoOps::new().with_crates_io_search_results("crate-a", vec!["0.1.0".to_string()]);
        let ctx = test_context(cargo.clone(), metadata);

        let cmd = MigrateToCratesIoCmd {
            dry_run: false,
            owner: None,
            start_from: None,
        };
        cmd.run(&ctx).unwrap();

        assert!(cargo.published_crates_io().is_empty());
    }

    #[test]
    fn test_uses_tag_version_for_crates_io_check_when_main_has_moved() {
        // crate-a: workspace=0.2.0, tag=0.1.0, already published at 0.1.0 — skip.
        // crate-b: workspace=0.2.0, tag=0.2.0, not on crates.io — publish from worktree.
        let metadata = FakeMetadataOps::new()
            .with_crate(meta("crate-a", "0.2.0"))
            .with_crate(meta("crate-b", "0.2.0"));

        let cargo =
            FakeCargoOps::new().with_crates_io_search_results("crate-a", vec!["0.1.0".to_string()]);
        let git = FakeGitOps::new().with_tags(["crate-a@0.1.0", "crate-b@0.2.0"]);
        let ctx = test_context_with_git(cargo.clone(), metadata, git);

        let cmd = MigrateToCratesIoCmd {
            dry_run: false,
            owner: None,
            start_from: None,
        };
        cmd.run(&ctx).unwrap();

        // crate-a already on crates.io at its tag version — skipped
        assert!(cargo.published_crates_io().is_empty());
        // crate-b published via worktree (tag version == workspace version)
        let at_path = cargo.published_crates_io_at_path();
        assert_eq!(at_path.len(), 1);
        assert!(at_path[0].ends_with("crates/crate-b/Cargo.toml"));
    }

    #[test]
    fn test_publishes_from_tag_worktree_when_main_has_moved() {
        // crate-a: workspace 0.2.0, last tag 0.1.0, not yet on crates.io.
        // Should publish 0.1.0 from a worktree checked out at that tag.
        let metadata = FakeMetadataOps::new().with_crate(meta("crate-a", "0.2.0"));

        let cargo = FakeCargoOps::new();
        let git = FakeGitOps::new().with_tags(["crate-a@0.1.0"]);
        let ctx = test_context_with_git(cargo.clone(), metadata, git);

        let cmd = MigrateToCratesIoCmd {
            dry_run: false,
            owner: None,
            start_from: None,
        };
        cmd.run(&ctx).unwrap();

        // Normal publish not called — worktree path used instead
        assert!(cargo.published_crates_io().is_empty());
        let at_path = cargo.published_crates_io_at_path();
        assert_eq!(at_path.len(), 1);
        assert!(at_path[0].ends_with("crates/crate-a/Cargo.toml"));
    }

    #[test]
    fn test_uses_worktree_when_tag_matches_workspace_version() {
        // Even when the tag version equals the workspace version, the tag's
        // Cargo.toml still carries registry = "..." entries that must be stripped
        // before publishing. The worktree path must be taken in this case too.
        let metadata = FakeMetadataOps::new().with_crate(meta("crate-a", "0.1.0"));

        let cargo = FakeCargoOps::new();
        let git = FakeGitOps::new().with_tags(["crate-a@0.1.0"]);
        let ctx = test_context_with_git(cargo.clone(), metadata, git);

        let cmd = MigrateToCratesIoCmd {
            dry_run: false,
            owner: None,
            start_from: None,
        };
        cmd.run(&ctx).unwrap();

        assert!(cargo.published_crates_io().is_empty());
        let at_path = cargo.published_crates_io_at_path();
        assert_eq!(at_path.len(), 1);
        assert!(at_path[0].ends_with("crates/crate-a/Cargo.toml"));
    }

    #[test]
    fn test_expand_with_deps_adds_missing_dependency() {
        use crate::workspace::{CrateInfo, DependencyState, Workspace};
        use semver::Version;

        let mut crate_b = CrateInfo::new("crate-b", Version::new(0, 2, 0), "crates/b");
        crate_b
            .internal_deps
            .insert("crate-a".to_string(), DependencyState::Unpinned);

        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateInfo::new("crate-a", Version::new(0, 1, 0), "crates/a"),
                crate_b,
            ],
        );

        let to_publish = vec![
            ("crate-a".to_string(), "0.1.0".to_string()),
            ("crate-b".to_string(), "0.2.0".to_string()),
        ];

        let (expanded, auto_added) =
            expand_with_deps(&["crate-b".to_string()], &to_publish, &workspace);

        assert!(expanded.contains(&"crate-a".to_string()));
        assert!(expanded.contains(&"crate-b".to_string()));
        assert_eq!(auto_added, vec!["crate-a"]);
    }

    #[test]
    fn test_expand_with_deps_no_additions_when_deps_already_selected() {
        use crate::workspace::{CrateInfo, DependencyState, Workspace};
        use semver::Version;

        let mut crate_b = CrateInfo::new("crate-b", Version::new(0, 2, 0), "crates/b");
        crate_b
            .internal_deps
            .insert("crate-a".to_string(), DependencyState::Unpinned);

        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateInfo::new("crate-a", Version::new(0, 1, 0), "crates/a"),
                crate_b,
            ],
        );

        let to_publish = vec![
            ("crate-a".to_string(), "0.1.0".to_string()),
            ("crate-b".to_string(), "0.2.0".to_string()),
        ];

        let selected = vec!["crate-a".to_string(), "crate-b".to_string()];
        let (_, auto_added) = expand_with_deps(&selected, &to_publish, &workspace);
        assert!(auto_added.is_empty());
    }

    #[test]
    fn test_expand_with_deps_transitive() {
        use crate::workspace::{CrateInfo, DependencyState, Workspace};
        use semver::Version;

        let mut crate_b = CrateInfo::new("crate-b", Version::new(0, 1, 0), "crates/b");
        crate_b
            .internal_deps
            .insert("crate-a".to_string(), DependencyState::Unpinned);
        let mut crate_c = CrateInfo::new("crate-c", Version::new(0, 1, 0), "crates/c");
        crate_c
            .internal_deps
            .insert("crate-b".to_string(), DependencyState::Unpinned);

        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateInfo::new("crate-a", Version::new(0, 1, 0), "crates/a"),
                crate_b,
                crate_c,
            ],
        );

        let to_publish = vec![
            ("crate-a".to_string(), "0.1.0".to_string()),
            ("crate-b".to_string(), "0.1.0".to_string()),
            ("crate-c".to_string(), "0.1.0".to_string()),
        ];

        let (expanded, auto_added) =
            expand_with_deps(&["crate-c".to_string()], &to_publish, &workspace);

        assert!(expanded.contains(&"crate-a".to_string()));
        assert!(expanded.contains(&"crate-b".to_string()));
        assert!(expanded.contains(&"crate-c".to_string()));
        assert_eq!(auto_added, vec!["crate-a", "crate-b"]);
    }

    fn write_temp_toml(name: &str, content: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("migrate_test_{}.toml", name));
        std::fs::write(&path, content).unwrap();
        path
    }

    fn read_temp_toml(path: &std::path::Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn test_prepare_workspace_strips_registry_from_inline_path_dep() {
        let path = write_temp_toml(
            "strip_inline",
            "[workspace.package]\nlicense = \"MIT OR Apache-2.0\"\n\
             [workspace.dependencies]\n\
             apollo-errors = { path = \"crates/apollo-errors\", registry = \"apollo\", version = \"0.1.0\" }\n\
             apollo-utils = { path = \"crates/apollo-utils\", version = \"0.2.0\" }\n\
             serde = { registry = \"apollo\", version = \"1.0\" }\n",
        );
        prepare_workspace_toml(&path, "Elastic-2.0").unwrap();
        let doc: toml_edit::DocumentMut = read_temp_toml(&path).parse().unwrap();
        let deps = &doc["workspace"]["dependencies"];
        // Path dep: registry removed
        assert!(deps["apollo-errors"].get("registry").is_none());
        // Path dep without registry: unchanged
        assert!(deps["apollo-utils"].get("registry").is_none());
        // Non-path external dep: registry kept
        assert!(deps["serde"].get("registry").is_some());
    }

    #[test]
    fn test_prepare_workspace_strips_registry_from_block_table_path_dep() {
        let path = write_temp_toml(
            "strip_block",
            "[workspace.package]\nlicense = \"MIT OR Apache-2.0\"\n\
             [workspace.dependencies.apollo-errors]\n\
             path = \"crates/apollo-errors\"\n\
             registry = \"apollo\"\n\
             version = \"0.1.0\"\n\
             \n\
             [workspace.dependencies.serde]\n\
             registry = \"apollo\"\n\
             version = \"1.0\"\n",
        );
        prepare_workspace_toml(&path, "Elastic-2.0").unwrap();
        let doc: toml_edit::DocumentMut = read_temp_toml(&path).parse().unwrap();
        let deps = &doc["workspace"]["dependencies"];
        assert!(deps["apollo-errors"].get("registry").is_none());
        assert!(deps["serde"].get("registry").is_some());
    }

    #[test]
    fn test_prepare_workspace_updates_license() {
        let path = write_temp_toml(
            "license_update",
            "[workspace.package]\nlicense = \"MIT OR Apache-2.0\"\n",
        );
        prepare_workspace_toml(&path, "Elastic-2.0").unwrap();
        let doc: toml_edit::DocumentMut = read_temp_toml(&path).parse().unwrap();
        assert_eq!(
            doc["workspace"]["package"]["license"].as_str(),
            Some("Elastic-2.0")
        );
    }

    #[test]
    fn test_prepare_workspace_noop_when_no_workspace_section() {
        let path = write_temp_toml("strip_noop", "[package]\nname = \"foo\"\n");
        prepare_workspace_toml(&path, "Elastic-2.0").unwrap();
        // No workspace section — file unchanged (no crash)
        let content = read_temp_toml(&path);
        assert!(content.contains("[package]"));
    }
}
