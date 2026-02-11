//! Generate release plan

use crate::cmd::publish_external::build_version;
use crate::release_plan::{create_release_plan, create_release_plan_with_additions};
use crate::services::{Context, FakeFileOps};
use crate::support::interactive;
use crate::version::{
    normalize_internal_dependencies, update_cargo_toml_version, update_git_deps_to_registry,
};
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{IntoDiagnostic, Result, bail};
use semver::Version;
use std::collections::{HashMap, HashSet};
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
        let workspace_root = ctx.workspace_root();
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root, &*ctx.fs)? {
                Some(name) => name,
                None => bail!("No crate specified. Usage: release plan <CRATE>"),
            },
        };

        let workspace = Workspace::load_with_context(ctx)?;

        // Check for related crates (e.g., derive macros) with changes
        let related = interactive::find_related_crates_with_changes(&workspace, &crate_name);
        let additional = interactive::prompt_include_related_crates(&related)?;

        // Create release plan with any additional crates the user confirmed
        let release_plan = if additional.is_empty() {
            create_release_plan(&workspace, &crate_name)?
        } else {
            create_release_plan_with_additions(&workspace, &crate_name, &additional)?
        };

        // Validate that the crate has changes
        if !release_plan.primary_has_changes {
            bail!(
                "Crate '{}' has no changes since last release ({})",
                crate_name,
                release_plan.primary_last_tag.as_ref().unwrap()
            );
        }

        let mut release_plan = release_plan;

        // Override version if specified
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

        // Show diff if requested
        if self.diff {
            self.show_diff(ctx, &workspace, &release_plan)?;
        }

        Ok(())
    }

    fn show_diff(
        &self,
        ctx: &Context,
        workspace: &Workspace,
        plan: &crate::release_plan::ReleasePlan,
    ) -> Result<()> {
        let workspace_root = ctx.workspace_root();

        // Build version map for dependency updates (SAME as update.rs)
        // Start with crates being released
        let mut version_map: HashMap<String, Version> = plan
            .releases
            .iter()
            .map(|r| (r.name.clone(), r.new_version.clone()))
            .collect();

        // Also include unpinned path deps that have published versions
        // This handles deps that aren't being released but need to be pinned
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

        // Build map of external git deps -> published versions (SAME as update.rs)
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

        // Apply the EXACT SAME transformations as update.rs
        for release in &plan.releases {
            let crate_info = workspace.get_crate(&release.name).unwrap();
            let cargo_toml = workspace_root.join(&crate_info.path).join("Cargo.toml");

            // Update crate version (SAME as update.rs)
            update_cargo_toml_version(&cargo_toml, &release.new_version, &fake_fs)?;

            // Normalize internal deps to workspace = true (SAME as update.rs)
            normalize_internal_dependencies(&cargo_toml, &internal_crates, &fake_fs)?;

            // Update external git dependencies to registry versions (SAME as update.rs)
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
                // Get relative path for display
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
    let before_lines: Vec<&str> = before.lines().collect();
    let after_lines: Vec<&str> = after.lines().collect();

    // Simple line-by-line diff (not a true unified diff, but good enough for preview)
    let mut i = 0;
    let mut j = 0;

    while i < before_lines.len() || j < after_lines.len() {
        let before_line = before_lines.get(i);
        let after_line = after_lines.get(j);

        match (before_line, after_line) {
            (Some(b), Some(a)) if b == a => {
                // Lines match, show context
                println!(" {}", b);
                i += 1;
                j += 1;
            }
            (Some(b), Some(a)) => {
                // Lines differ
                println!("{}", format!("-{}", b).red());
                println!("{}", format!("+{}", a).green());
                i += 1;
                j += 1;
            }
            (Some(b), None) => {
                // Line removed
                println!("{}", format!("-{}", b).red());
                i += 1;
            }
            (None, Some(a)) => {
                // Line added
                println!("{}", format!("+{}", a).green());
                j += 1;
            }
            (None, None) => break,
        }
    }
}
