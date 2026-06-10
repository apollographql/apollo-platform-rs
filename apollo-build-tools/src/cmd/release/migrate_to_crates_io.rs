//! Publish all workspace crates to crates.io
//!
//! One-time migration command for moving from a private registry to crates.io.
//! Publishes every publishable workspace crate at its current version in
//! dependency order, skipping any already present on crates.io.

use crate::services::Context;
use crate::support::interactive::is_interactive;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{IntoDiagnostic, Result, bail};
use std::collections::HashSet;

/// Publish all workspace crates to crates.io (migration only)
///
/// Publishes every non-binary, non-internal workspace crate at its current
/// version in dependency order. Crates whose current version is already on
/// crates.io are skipped, so this command is safe to re-run.
#[derive(Args)]
pub(crate) struct MigrateToCratesIoCmd {
    /// Dry-run mode: show what would be published without publishing
    #[arg(long)]
    pub dry_run: bool,

    /// Start from this crate in topological order, skipping all crates before it
    #[arg(long)]
    pub start_from: Option<String>,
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

        let mut to_publish = Vec::new();
        let mut already_published = Vec::new();

        for name in &ordered {
            let crate_info = workspace.get_crate(name).unwrap();
            let workspace_version = crate_info.version.to_string();

            // Check crates.io using the last-tagged version when available: if the
            // workspace has been bumped since the last release, the tag version is
            // what was actually released to the internal registry.
            let check_version = crate_info
                .last_tag
                .as_deref()
                .and_then(|tag| tag.rsplit_once('@').map(|(_, v)| v.to_string()))
                .unwrap_or_else(|| workspace_version.clone());

            let existing = ctx.cargo.search_crates_io(name)?;
            if existing.iter().any(|v| v == &check_version) {
                already_published.push((name.clone(), check_version));
            } else {
                to_publish.push((name.clone(), workspace_version));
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
            let all_names: Vec<String> = to_publish.iter().map(|(name, _)| name.clone()).collect();
            let mut ms = cliclack::multiselect("Select crates to publish:");
            for (name, version) in &to_publish {
                ms = ms.item(name.clone(), name, format!("v{}", version));
            }
            let selected: Vec<String> = ms
                .initial_values(all_names)
                .required(false)
                .interact()
                .into_diagnostic()?;

            let (expanded, auto_added) = expand_with_deps(&selected, &to_publish, &workspace);
            if !auto_added.is_empty() {
                let mut sorted_added = auto_added.clone();
                sorted_added.sort();
                println!(
                    "{}",
                    format!(
                        "Auto-including {} required {}:",
                        sorted_added.len(),
                        if sorted_added.len() == 1 {
                            "dependency"
                        } else {
                            "dependencies"
                        }
                    )
                    .dimmed()
                );
                for dep in &sorted_added {
                    println!("  {}", dep.dimmed());
                }
                println!();
            }

            let expanded_set: HashSet<String> = expanded.into_iter().collect();
            to_publish.retain(|(name, _)| expanded_set.contains(name));
        } else {
            println!("{}", "To publish:".bold());
            for (name, version) in &to_publish {
                println!("  {} v{}", name.cyan(), version);
            }
            println!();
        }

        if to_publish.is_empty() {
            println!("{}", "No crates selected.".yellow());
            return Ok(());
        }

        if self.dry_run {
            println!("{}", "[dry-run] No crates were published.".yellow());
            return Ok(());
        }

        println!("{}", "Publishing...".bold());
        for (name, version) in &to_publish {
            print!("  {} v{}... ", name.cyan(), version);
            ctx.cargo.publish_crates_io(name, false)?;
            println!("{}", "done".green());
        }

        println!();
        println!("{}", "Migration complete.".green().bold());

        Ok(())
    }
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

    fn test_context(cargo: FakeCargoOps, metadata: FakeMetadataOps) -> Context {
        Context::test_with_all_fakes(
            FakeGitOps::new(),
            cargo,
            FakeGithubOps::new(),
            FakeFileOps::new(),
            metadata,
            FakeSemverOps::new(),
        )
    }

    fn test_context_with_git(
        cargo: FakeCargoOps,
        metadata: FakeMetadataOps,
        git: FakeGitOps,
    ) -> Context {
        Context::test_with_all_fakes(
            git,
            cargo,
            FakeGithubOps::new(),
            FakeFileOps::new(),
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
            start_from: None,
        };
        cmd.run(&ctx).unwrap();

        // crate-a must come before crate-b
        let published = cargo.published_crates_io();
        assert_eq!(published, vec!["crate-a", "crate-b"]);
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
            start_from: None,
        };
        cmd.run(&ctx).unwrap();

        assert_eq!(cargo.published_crates_io(), vec!["crate-b"]);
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
            start_from: None,
        };
        cmd.run(&ctx).unwrap();

        assert!(cargo.published_crates_io().is_empty());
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
            start_from: Some("crate-b".to_string()),
        };
        cmd.run(&ctx).unwrap();

        let published = cargo.published_crates_io();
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
            start_from: None,
        };
        cmd.run(&ctx).unwrap();

        assert!(cargo.published_crates_io().is_empty());
    }

    #[test]
    fn test_uses_tag_version_for_crates_io_check_when_main_has_moved() {
        // Workspace has bumped crate-a to 0.2.0, but the last tag is 0.1.0.
        // The migration should recognise 0.1.0 as already published and skip it.
        let metadata = FakeMetadataOps::new()
            .with_crate(meta("crate-a", "0.2.0"))
            .with_crate(meta("crate-b", "0.2.0"));

        let cargo =
            FakeCargoOps::new().with_crates_io_search_results("crate-a", vec!["0.1.0".to_string()]);
        let git = FakeGitOps::new().with_tags(["crate-a@0.1.0"]);
        let ctx = test_context_with_git(cargo.clone(), metadata, git);

        let cmd = MigrateToCratesIoCmd {
            dry_run: false,
            start_from: None,
        };
        cmd.run(&ctx).unwrap();

        // crate-a already on crates.io at its tag version — only crate-b published
        assert_eq!(cargo.published_crates_io(), vec!["crate-b"]);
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

        // User only selects crate-b; crate-a should be auto-added as a dependency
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

        // Selecting only crate-c should pull in crate-b and crate-a transitively
        let (expanded, auto_added) =
            expand_with_deps(&["crate-c".to_string()], &to_publish, &workspace);

        assert!(expanded.contains(&"crate-a".to_string()));
        assert!(expanded.contains(&"crate-b".to_string()));
        assert!(expanded.contains(&"crate-c".to_string()));
        assert_eq!(auto_added, vec!["crate-a", "crate-b"]);
    }
}
