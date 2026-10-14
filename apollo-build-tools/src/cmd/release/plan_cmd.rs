//! Generate release plan

use crate::cmd::publish_external::build_version;
use crate::commits::BumpLevel;
use crate::release_plan::{ReleaseReason, create_release_plan, create_release_plan_with_additions};
use crate::services::{Context, FakeFileOps};
use crate::support::interactive;
use crate::version::{
    bump_version, normalize_internal_dependencies, update_cargo_toml_version,
    update_git_deps_to_registry,
};
use crate::workspace::Workspace;
use clap::Args;
use miette::{IntoDiagnostic, Result, bail};
use semver::Version;
use std::collections::{HashMap, HashSet};
use std::io::IsTerminal;
use std::path::PathBuf;

#[derive(Args)]
pub(crate) struct PlanCmd {
    /// The crate to release (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Output format (text, json)
    #[arg(long, default_value = "text")]
    pub format: String,

    /// Show diff of Cargo.toml changes that would be made
    #[arg(long)]
    pub diff: bool,

    /// Target version (uses calculated version if not specified)
    #[arg(long)]
    pub version: Option<String>,
}

impl PlanCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        // Use interactive UI for text format in terminal
        if self.format == "text" && std::io::stdin().is_terminal() {
            self.run_interactive(ctx)
        } else {
            self.run_non_interactive(ctx)
        }
    }

    fn run_interactive(&self, ctx: &Context) -> Result<()> {
        use cliclack::{intro, log, multiselect, outro, spinner};

        let workspace_root = ctx.workspace_root();

        // Get crate name
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root, &*ctx.fs)? {
                Some(name) => name,
                None => {
                    bail!("No crate specified. Usage: release plan <CRATE>");
                }
            },
        };

        intro(format!("Release Plan: {}", crate_name)).into_diagnostic()?;

        // Load workspace
        let sp = spinner();
        sp.start("Loading workspace...");
        let workspace = Workspace::load_from_metadata(ctx)?;
        sp.stop(format!("Found {} crates", workspace.crates.len()));

        // Check for related crates with changes
        let related = interactive::find_related_crates_with_changes(&workspace, &crate_name);

        // Multi-select for related crates
        let additional: Vec<String> = if related.is_empty() {
            vec![]
        } else {
            let mut ms = multiselect(format!(
                "Include related crates? ({} found with changes)",
                related.len()
            ));

            let initial: Vec<String> = related.iter().map(|rc| rc.name.clone()).collect();

            for rc in &related {
                let commit_summary = if rc.commits.len() == 1 {
                    format!("1 commit: {}", rc.commits[0])
                } else {
                    format!("{} commits", rc.commits.len())
                };
                ms = ms.item(rc.name.clone(), &rc.name, commit_summary);
            }

            ms.initial_values(initial)
                .required(false)
                .interact()
                .into_diagnostic()?
        };

        // Create release plan
        let sp = spinner();
        sp.start("Analyzing changes...");
        let release_plan = if additional.is_empty() {
            create_release_plan(&workspace, &crate_name)?
        } else {
            create_release_plan_with_additions(&workspace, &crate_name, &additional)?
        };

        // Validate that the crate has changes
        if !release_plan.primary_has_changes {
            sp.stop("No changes found");
            log::warning(format!(
                "Crate '{}' has no changes since last release ({})",
                crate_name,
                release_plan.primary_last_tag.as_ref().unwrap()
            ))
            .into_diagnostic()?;
            return Ok(());
        }

        let commit_count: usize = release_plan
            .releases
            .iter()
            .map(|r| {
                workspace
                    .get_crate(&r.name)
                    .map(|c| c.commits_since_tag.len())
                    .unwrap_or(0)
            })
            .sum();
        sp.stop(format!(
            "Found {} commits across {} crates",
            commit_count,
            release_plan.releases.len()
        ));

        let mut release_plan = release_plan;

        // Override version if specified via CLI
        if let Some(version_str) = &self.version {
            let version = Version::parse(version_str)
                .map_err(|e| miette::miette!("Invalid version '{}': {}", version_str, e))?;
            release_plan.override_primary_version(version);
        } else {
            // Prompt for version bump for each crate
            let release_names: Vec<String> = release_plan
                .releases
                .iter()
                .map(|r| r.name.clone())
                .collect();

            for crate_name in &release_names {
                let release = release_plan
                    .releases
                    .iter()
                    .find(|r| &r.name == crate_name)
                    .expect("crate should be in releases");
                let suggested_bump = release.actual_bump();
                let current_version = release.current_version.clone();
                let is_primary = crate_name == &release_plan.primary_crate;

                let bump_options: Vec<(BumpLevel, String, String)> =
                    [BumpLevel::Patch, BumpLevel::Minor, BumpLevel::Major]
                        .into_iter()
                        .map(|level| {
                            let new_ver = bump_version(&current_version, level);
                            let label = match level {
                                BumpLevel::Major => "Major",
                                BumpLevel::Minor => "Minor",
                                BumpLevel::Patch => "Patch",
                                BumpLevel::None => "None",
                            };
                            let hint = format!("{} → {}", current_version, new_ver);
                            (level, label.to_string(), hint)
                        })
                        .collect();

                let prompt = if is_primary {
                    format!("{} (primary)", crate_name)
                } else {
                    crate_name.clone()
                };

                let mut selector = cliclack::select(prompt);
                for (level, label, hint) in &bump_options {
                    selector = selector.item(*level, label, hint);
                }

                let selected_bump: BumpLevel = selector
                    .initial_value(suggested_bump)
                    .interact()
                    .into_diagnostic()?;

                if selected_bump != suggested_bump {
                    let new_version = bump_version(&current_version, selected_bump);
                    release_plan.override_crate_version(crate_name, new_version);
                }
            }
        }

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

    fn run_non_interactive(&self, ctx: &Context) -> Result<()> {
        let crate_name = self
            .crate_name
            .as_ref()
            .ok_or_else(|| miette::miette!("Crate name required in non-interactive mode"))?;

        let workspace = Workspace::load_from_metadata(ctx)?;
        let release_plan = create_release_plan(&workspace, crate_name)?;

        if !release_plan.primary_has_changes {
            bail!(
                "Crate '{}' has no changes since last release ({})",
                crate_name,
                release_plan.primary_last_tag.as_ref().unwrap()
            );
        }

        let mut release_plan = release_plan;

        if let Some(version_str) = &self.version {
            let version = Version::parse(version_str)
                .map_err(|e| miette::miette!("Invalid version '{}': {}", version_str, e))?;
            release_plan.override_primary_version(version);
        }

        match self.format.as_str() {
            "json" => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&release_plan).into_diagnostic()?
                );
            }
            _ => {
                release_plan.print();
            }
        }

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
                        && let Some(last_tag) = &dep_info.last_tag
                        && let Some(version_str) = last_tag.split('@').next_back()
                        && let Ok(version) = Version::parse(version_str)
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
