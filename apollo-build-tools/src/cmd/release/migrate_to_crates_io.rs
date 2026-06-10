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
use dialoguer::MultiSelect;
use miette::{Result, bail};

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
                .ok_or_else(|| miette::miette!("--start-from crate '{}' not found in publishable workspace crates", start))?;
            let skipped = ordered.drain(..pos).collect::<Vec<_>>();
            if !skipped.is_empty() {
                println!("{}", format!("Skipping {} crate(s) before {}:", skipped.len(), start).dimmed());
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
            let version = crate_info.version.to_string();
            let existing = ctx.cargo.search_crates_io(name)?;
            if existing.iter().any(|v| v == &version) {
                already_published.push((name.clone(), version));
            } else {
                to_publish.push((name.clone(), version));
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
            let items: Vec<String> = to_publish
                .iter()
                .map(|(name, version)| format!("{} v{}", name, version))
                .collect();
            let defaults = vec![true; items.len()];
            let selected = MultiSelect::new()
                .with_prompt("Select crates to publish (space to toggle, enter to confirm)")
                .items(&items)
                .defaults(&defaults)
                .interact()
                .map_err(|e| miette::miette!("Selection cancelled: {}", e))?;
            to_publish = selected.into_iter().map(|i| to_publish[i].clone()).collect();
            println!();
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

        let cmd = MigrateToCratesIoCmd { dry_run: false, start_from: None };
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

        let cmd = MigrateToCratesIoCmd { dry_run: false, start_from: None };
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

        let cmd = MigrateToCratesIoCmd { dry_run: true, start_from: None };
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

        let cmd = MigrateToCratesIoCmd { dry_run: false, start_from: None };
        cmd.run(&ctx).unwrap();

        assert!(cargo.published_crates_io().is_empty());
    }
}
