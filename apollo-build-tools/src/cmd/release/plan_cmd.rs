//! Generate release plan

use crate::cmd::publish_external::build_version;
use crate::cmd::release::choices::{ChoiceArgs, Choices, TerminalAsk};
use crate::commits::BumpLevel;
use crate::release_plan::ReleaseReason;
use crate::services::{Context, FakeFileOps};
use crate::support::interactive::{self, Interactivity, MissingAnswers};
use crate::version::{
    normalize_internal_dependencies, update_cargo_toml_version, update_git_deps_to_registry,
};
use crate::workspace::Workspace;
use clap::Args;
use miette::{IntoDiagnostic, Result};
use semver::Version;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

#[derive(Args)]
pub(crate) struct PlanCmd {
    /// The crate to release (asked for in a terminal if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Print the plan as one JSON document on stdout
    #[arg(long, conflicts_with = "diff")]
    pub json: bool,

    /// Show diff of Cargo.toml changes that would be made
    #[arg(long)]
    pub diff: bool,

    #[command(flatten)]
    pub choices: ChoiceArgs,
}

impl PlanCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let interactivity = Interactivity::detect(ctx, self.choices.yes.yes);
        if !self.json && interactivity.can_prompt() {
            self.run_interactive(ctx)
        } else {
            self.run_non_interactive(ctx, interactivity)
        }
    }

    fn run_interactive(&self, ctx: &Context) -> Result<()> {
        use cliclack::{intro, log, outro, spinner};

        let interactivity = Interactivity::Prompt;
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => interactive::select_crate(interactivity, ctx.workspace_root(), &*ctx.fs)?,
        };

        intro(format!("Release Plan: {}", crate_name)).into_diagnostic()?;

        // Load workspace
        let sp = spinner();
        sp.start("Loading workspace...");
        let workspace = Workspace::load_from_metadata(ctx)?;
        sp.stop(format!("Found {} crates", workspace.crates.len()));

        let mut ask = TerminalAsk;
        let mut choices = Choices::new(&self.choices, interactivity, &mut ask);
        let mut release_plan = choices.plan(&workspace, &crate_name)?;

        // Validate that the crate has changes
        if !release_plan.primary_has_changes {
            log::warning(format!(
                "Crate '{}' has no changes since last release ({})",
                crate_name,
                release_plan.primary_last_tag.as_ref().unwrap()
            ))
            .into_diagnostic()?;
            return Ok(());
        }

        choices.versions(&workspace, &mut release_plan)?;
        choices.finish()?;

        // Display release plan
        log::info("Release Plan").into_diagnostic()?;
        self.print_plan(&release_plan);

        // Show diff if requested
        if self.diff {
            self.show_diff(ctx, &workspace, &release_plan)?;
        }

        outro("Run `release start` to begin this release.").into_diagnostic()?;

        Ok(())
    }

    fn run_non_interactive(&self, ctx: &Context, interactivity: Interactivity) -> Result<()> {
        let crate_name = self
            .crate_name
            .as_ref()
            .ok_or_else(|| MissingAnswers::required("<CRATE>"))?;

        let workspace = Workspace::load_from_metadata(ctx)?;
        let mut ask = TerminalAsk;
        let mut choices = Choices::new(&self.choices, interactivity, &mut ask);
        let mut release_plan = choices.plan(&workspace, crate_name)?;

        if release_plan.primary_has_changes {
            choices.versions(&workspace, &mut release_plan)?;
            choices.finish()?;
        } else {
            eprintln!(
                "Crate '{}' has no changes since last release ({})",
                crate_name,
                release_plan.primary_last_tag.as_ref().unwrap()
            );
        }

        if self.json {
            println!(
                "{}",
                serde_json::to_string_pretty(&release_plan).into_diagnostic()?
            );
            return Ok(());
        }
        if !release_plan.primary_has_changes {
            return Ok(());
        }
        release_plan.print();

        if self.diff {
            self.show_diff(ctx, &workspace, &release_plan)?;
        }

        Ok(())
    }

    fn print_plan(&self, plan: &crate::release_plan::ReleasePlan) {
        use colored::Colorize;

        println!();

        // Show unpublished dependencies warning
        if !plan.unpublished_deps.is_empty() {
            println!("{}", "❌ Unpublished Dependencies:".red().bold());
            for dep in &plan.unpublished_deps {
                println!(
                    "   {} depends on {} (never published)",
                    dep.crate_name,
                    dep.dependency.red().bold()
                );
            }
            println!();
        }

        for release in &plan.releases {
            let bump_str = match release.actual_bump() {
                BumpLevel::Major => "major",
                BumpLevel::Minor => "minor",
                BumpLevel::Patch => "patch",
                BumpLevel::None => "none",
            };
            let is_primary = release.name == plan.primary_crate;
            let marker = if is_primary { " ◀" } else { "" };

            println!(
                "   {} {} → {} ({}){}",
                release.name, release.current_version, release.new_version, bump_str, marker
            );

            match &release.reason {
                ReleaseReason::HasChanges { commits } | ReleaseReason::FirstRelease { commits } => {
                    if commits.is_empty() {
                        println!("      • initial release");
                    } else {
                        for commit in commits {
                            println!("      • {}", commit.message);
                        }
                    }
                }
                ReleaseReason::UnpinnedDependency { dependency } => {
                    println!("      • dependency update: {}", dependency);
                }
                ReleaseReason::Pre1MinorDependency { dependency } => {
                    println!("      • pre-1.0 minor bump: {}", dependency);
                }
            }
            println!();
        }
    }

    fn show_diff(
        &self,
        ctx: &Context,
        workspace: &Workspace,
        plan: &crate::release_plan::ReleasePlan,
    ) -> Result<()> {
        use colored::Colorize;

        let workspace_root = ctx.workspace_root();

        // Build version map for dependency updates
        let mut version_map: HashMap<String, Version> = plan
            .releases
            .iter()
            .map(|r| (r.name.clone(), r.new_version.clone()))
            .collect();

        // Also include unpinned path deps that have published versions
        for release in &plan.releases {
            if let Some(crate_info) = workspace.get_crate(&release.name) {
                for (dep_name, state) in &crate_info.internal_deps {
                    if state.is_unpinned()
                        && !version_map.contains_key(dep_name)
                        && let Some(dep_info) = workspace.get_crate(dep_name)
                        && let Some(version) = workspace.last_release(dep_info)
                    {
                        version_map.insert(dep_name.clone(), version);
                    }
                }
            }
        }

        // Build map of external git deps -> published versions
        let external_versions: HashMap<String, Version> = plan
            .external_deps
            .iter()
            .flat_map(|dep| {
                let version = build_version(&dep.base_version, dep.short_commit()).ok();
                dep.crates
                    .iter()
                    .filter_map(move |crate_name| version.clone().map(|v| (crate_name.clone(), v)))
            })
            .collect();

        // Collect all Cargo.toml paths and their original contents
        let mut cargo_tomls: Vec<(PathBuf, String)> = Vec::new();
        for release in &plan.releases {
            let crate_info = workspace.get_crate(&release.name).unwrap();
            let cargo_toml = workspace_root.join(&crate_info.path).join("Cargo.toml");
            let content = ctx.fs.read(&cargo_toml)?;
            cargo_tomls.push((cargo_toml, content));
        }

        // Create FakeFileOps with all the original contents
        let fake_fs = FakeFileOps::with_files(
            cargo_tomls
                .iter()
                .map(|(path, content)| (path.to_string_lossy().into_owned(), content.as_str())),
        );

        // Build set of internal crates being released for normalization
        let internal_crates: HashSet<String> = version_map.keys().cloned().collect();

        // Apply the transformations
        for release in &plan.releases {
            let crate_info = workspace.get_crate(&release.name).unwrap();
            let cargo_toml = workspace_root.join(&crate_info.path).join("Cargo.toml");

            update_cargo_toml_version(&cargo_toml, &release.new_version, &fake_fs)?;
            normalize_internal_dependencies(&cargo_toml, &internal_crates, &fake_fs)?;

            if !external_versions.is_empty()
                && let Some(registry_name) = &ctx.publish.registry_name
            {
                update_git_deps_to_registry(
                    &cargo_toml,
                    &external_versions,
                    registry_name,
                    &fake_fs,
                )?;
            }
        }

        // Print the diffs
        println!();
        println!("{}", "Cargo.toml Changes:".bold().underline());
        println!();

        let mut any_changes = false;

        for (cargo_toml, before) in &cargo_tomls {
            let after = fake_fs.get(cargo_toml).unwrap_or_else(|| before.clone());

            if before != &after {
                any_changes = true;
                let rel_path = cargo_toml
                    .strip_prefix(workspace_root)
                    .unwrap_or(cargo_toml);
                println!("{}", format!("--- {}", rel_path.display()).red());
                println!("{}", format!("+++ {}", rel_path.display()).green());
                print_diff(before, &after);
                println!();
            }
        }

        if !any_changes {
            println!("{}", "No Cargo.toml changes would be made.".dimmed());
        }

        Ok(())
    }
}

/// Print a simple unified diff between two strings
fn print_diff(before: &str, after: &str) {
    use colored::Colorize;

    let before_lines: Vec<&str> = before.lines().collect();
    let after_lines: Vec<&str> = after.lines().collect();

    let mut i = 0;
    let mut j = 0;

    while i < before_lines.len() || j < after_lines.len() {
        let before_line = before_lines.get(i);
        let after_line = after_lines.get(j);

        match (before_line, after_line) {
            (Some(b), Some(a)) if b == a => {
                println!(" {}", b);
                i += 1;
                j += 1;
            }
            (Some(b), Some(a)) => {
                println!("{}", format!("-{}", b).red());
                println!("{}", format!("+{}", a).green());
                i += 1;
                j += 1;
            }
            (Some(b), None) => {
                println!("{}", format!("-{}", b).red());
                i += 1;
            }
            (None, Some(a)) => {
                println!("{}", format!("+{}", a).green());
                j += 1;
            }
            (None, None) => break,
        }
    }
}
