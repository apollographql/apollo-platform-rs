use crate::changelog::ChangelogGenerator;
use crate::commits::{BumpLevel, CommitValidator, ConventionalCommit};
use crate::graph::DependencyGraph;
use crate::version::{bump_version, parse_version, tag_name};
use colored::Colorize;
use miette::{bail, IntoDiagnostic, Result};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseItem {
    pub name: String,
    pub current_version: Version,
    pub new_version: Version,
    pub bump_level: BumpLevel,
    pub reason: String,
    pub commits: Vec<ConventionalCommit>,
    pub is_dependency_bump: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleasePlan {
    pub items: Vec<ReleaseItem>,
    pub primary_crate: String,
}

impl ReleasePlan {
    pub fn print(&self) {
        println!("{}", "Release Plan".bold().underline());
        println!();

        if self.items.is_empty() {
            println!("No releases needed.");
            return;
        }

        for (i, item) in self.items.iter().enumerate() {
            let version_change = format!(
                "{} → {}",
                item.current_version.to_string().yellow(),
                item.new_version.to_string().green()
            );

            let bump_str = match item.bump_level {
                BumpLevel::Major => "major".red(),
                BumpLevel::Minor => "minor".yellow(),
                BumpLevel::Patch => "patch".blue(),
                BumpLevel::None => "none".dimmed(),
            };

            let marker = if item.name == self.primary_crate {
                " ←".cyan().bold()
            } else {
                "".normal()
            };

            println!(
                "{}. {} {} ({}: {}){marker}",
                i + 1,
                item.name.bold(),
                version_change,
                bump_str,
                item.reason
            );

            if !item.commits.is_empty() && !item.is_dependency_bump {
                for commit in &item.commits {
                    let breaking_marker = if commit.breaking { "!" } else { "" };
                    let scope = commit
                        .scope
                        .as_ref()
                        .map(|s| format!("({s})"))
                        .unwrap_or_default();
                    println!(
                        "   - {}{scope}{breaking_marker}: {}",
                        commit.commit_type, commit.description
                    );
                }
            }
        }

        println!();
        println!(
            "Total: {} crate(s) to release",
            self.items.len().to_string().bold()
        );
    }
}

pub struct ReleasePlanner {
    workspace_root: PathBuf,
    graph: DependencyGraph,
    commit_validator: CommitValidator,
}

impl ReleasePlanner {
    pub fn new(workspace_root: &Path) -> Result<Self> {
        let graph = DependencyGraph::new(workspace_root)?;
        let commit_validator = CommitValidator::new(workspace_root)?;

        Ok(Self {
            workspace_root: workspace_root.to_path_buf(),
            graph,
            commit_validator,
        })
    }

    /// Create a release plan for a crate
    pub fn create_plan(&self, crate_name: &str, cascade: bool) -> Result<ReleasePlan> {
        let mut items = Vec::new();

        // First, collect all dependencies that need releasing (upstream)
        // Dependencies must be released before the primary crate
        if cascade {
            let dependencies = self.graph.get_transitive_dependencies(crate_name)?;

            for dep_name in dependencies {
                if let Some(item) = self.create_release_item(&dep_name, None)? {
                    items.push(item);
                }
            }
        }

        // Add the primary crate
        let primary_item = self
            .create_release_item(crate_name, None)?
            .unwrap_or_else(|| {
                // Even if no changes, create item for display purposes
                let crate_info = self.graph.get_crate(crate_name).unwrap();
                let current_version = parse_version(&crate_info.version).unwrap();
                ReleaseItem {
                    name: crate_name.to_string(),
                    current_version: current_version.clone(),
                    new_version: current_version,
                    bump_level: BumpLevel::None,
                    reason: "no changes".to_string(),
                    commits: vec![],
                    is_dependency_bump: false,
                }
            });
        items.push(primary_item);

        // If cascading, also add dependent crates (downstream)
        if cascade {
            let dependents = self.graph.get_transitive_dependents(crate_name)?;

            for dep_name in dependents {
                if let Some(item) =
                    self.create_release_item(&dep_name, Some(crate_name.to_string()))?
                {
                    items.push(item);
                }
            }
        }

        // Sort items in dependency order (dependencies first)
        let crate_names: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
        let sorted_names = self.graph.topological_sort(&crate_names)?;

        let items_map: HashMap<String, ReleaseItem> =
            items.into_iter().map(|i| (i.name.clone(), i)).collect();

        let sorted_items: Vec<ReleaseItem> = sorted_names
            .into_iter()
            .filter_map(|name| items_map.get(&name).cloned())
            .collect();

        Ok(ReleasePlan {
            items: sorted_items,
            primary_crate: crate_name.to_string(),
        })
    }

    /// Create a release item for a single crate
    ///
    /// Returns None if the crate has no changes and isn't a first release.
    /// If `triggered_by` is Some, this is a downstream dependency bump.
    fn create_release_item(
        &self,
        crate_name: &str,
        triggered_by: Option<String>,
    ) -> Result<Option<ReleaseItem>> {
        let crate_info = self.graph.get_crate(crate_name)?;
        let last_tag = self.commit_validator.get_last_tag(crate_name)?;
        let is_first_release = last_tag.is_none();
        let crate_path = crate_info.path.to_str();

        let commits = self
            .commit_validator
            .get_crate_commits(crate_name, crate_path, last_tag.as_deref())?;

        let bump_level = commits
            .iter()
            .map(|c| c.bump_level())
            .max()
            .unwrap_or(BumpLevel::None);

        let current_version = parse_version(&crate_info.version)?;

        if is_first_release {
            // First release - use current version as-is
            Ok(Some(ReleaseItem {
                name: crate_name.to_string(),
                current_version: current_version.clone(),
                new_version: current_version,
                bump_level: BumpLevel::None,
                reason: "initial release".to_string(),
                commits,
                is_dependency_bump: false,
            }))
        } else if let Some(trigger) = triggered_by {
            // Downstream dependency - at least patch bump for dependency update
            let effective_bump = if bump_level > BumpLevel::Patch {
                bump_level
            } else {
                BumpLevel::Patch
            };

            let is_dependency_bump = bump_level == BumpLevel::None;
            let reason = if is_dependency_bump {
                format!("dependency update ({} updated)", trigger)
            } else {
                self.describe_bump_reason(&commits)
            };

            Ok(Some(ReleaseItem {
                name: crate_name.to_string(),
                current_version: current_version.clone(),
                new_version: bump_version(&current_version, effective_bump),
                bump_level: effective_bump,
                reason,
                commits,
                is_dependency_bump,
            }))
        } else if bump_level == BumpLevel::None && commits.is_empty() {
            // No changes and not first release - skip
            Ok(None)
        } else {
            // Regular release with changes
            Ok(Some(ReleaseItem {
                name: crate_name.to_string(),
                current_version: current_version.clone(),
                new_version: bump_version(&current_version, bump_level),
                bump_level,
                reason: self.describe_bump_reason(&commits),
                commits,
                is_dependency_bump: false,
            }))
        }
    }

    /// Execute a release plan
    pub fn execute_release(&self, plan: &ReleasePlan, create_tags: bool) -> Result<()> {
        if plan.items.is_empty() {
            println!("Nothing to release.");
            return Ok(());
        }

        // Update versions in Cargo.toml files
        for item in &plan.items {
            self.update_crate_version(&item.name, &item.new_version)?;
            println!(
                "Updated {} to v{}",
                item.name.bold(),
                item.new_version.to_string().green()
            );
        }

        // Update dependency versions in dependent crates
        for item in &plan.items {
            self.update_dependency_versions(&item.name, &item.new_version)?;
        }

        // Generate changelogs
        let changelog_gen = ChangelogGenerator::new(&self.workspace_root)?;
        for item in &plan.items {
            let changelog =
                changelog_gen.generate(&item.name, Some(&item.new_version.to_string()))?;

            // Write changelog to crate directory
            let crate_info = self.graph.get_crate(&item.name)?;
            let changelog_path = crate_info.path.join("CHANGELOG.md");

            // Prepend to existing changelog or create new
            let existing = std::fs::read_to_string(&changelog_path).unwrap_or_default();
            let new_content = if existing.is_empty() {
                format!("# Changelog\n\n{changelog}")
            } else {
                // Insert after the header
                let parts: Vec<&str> = existing.splitn(2, "\n\n").collect();
                if parts.len() == 2 {
                    format!("{}\n\n{changelog}\n{}", parts[0], parts[1])
                } else {
                    format!("{changelog}\n{existing}")
                }
            };

            std::fs::write(&changelog_path, new_content).into_diagnostic()?;
            println!("Generated changelog for {}", item.name);
        }

        // Create git commit
        let commit_msg = self.generate_commit_message(plan);
        self.git_add_all()?;
        self.git_commit(&commit_msg)?;
        println!(
            "Created commit: {}",
            commit_msg.lines().next().unwrap_or("")
        );

        // Create tags
        if create_tags {
            for item in &plan.items {
                let tag = tag_name(&item.name, &item.new_version);
                self.git_tag(&tag)?;
                println!("Created tag: {}", tag.cyan());
            }
        }

        println!();
        println!("{}", "Release completed successfully!".green().bold());

        Ok(())
    }

    /// Check if breaking changes are properly marked in commits
    pub fn check_breaking_changes(&self, crate_name: &str, base: Option<&str>) -> Result<()> {
        // Get last tag for baseline comparison (since we don't publish to crates.io)
        let last_tag = base.map(String::from).or_else(|| {
            self.commit_validator
                .get_last_tag(crate_name)
                .ok()
                .flatten()
        });

        let Some(baseline_tag) = last_tag.clone() else {
            // No previous release, nothing to compare against
            println!(
                "No previous release tag found for {}. Skipping semver check.",
                crate_name
            );
            return Ok(());
        };

        println!(
            "Checking {} for breaking changes against {}...",
            crate_name, baseline_tag
        );

        // Run cargo-semver-checks with --baseline-rev to compare against git tag
        // instead of crates.io (since these crates aren't published)
        let output = Command::new("cargo")
            .args([
                "semver-checks",
                "--package",
                crate_name,
                "--baseline-rev",
                &baseline_tag,
            ])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);

        // cargo-semver-checks exits with non-zero if breaking changes found
        let has_breaking = !output.status.success();

        if has_breaking {
            println!("cargo-semver-checks output:\n{stdout}\n{stderr}");

            // Check if commits have breaking marker
            let crate_info = self.graph.get_crate(crate_name)?;
            let crate_path = crate_info.path.to_str();
            let commits = self
                .commit_validator
                .get_crate_commits(crate_name, crate_path, Some(&baseline_tag))?;

            let has_breaking_marker = commits.iter().any(|c| c.breaking);

            if !has_breaking_marker {
                bail!(
                    "cargo-semver-checks detected breaking changes in {}, but no commits are marked with '!'.\n\
                     Please mark breaking changes with '!' in the commit type (e.g., 'feat!:', 'fix!:').\n\n\
                     Baseline: {}\n\
                     Run `cargo semver-checks --package {} --baseline-rev {}` for details.",
                    crate_name,
                    baseline_tag,
                    crate_name,
                    baseline_tag,
                );
            }

            println!(
                "{}",
                "Breaking changes detected and properly marked with '!' in commits.".green()
            );
        } else {
            println!("No breaking changes detected in {}.", crate_name);
        }

        Ok(())
    }

    fn describe_bump_reason(&self, commits: &[ConventionalCommit]) -> String {
        let has_breaking = commits.iter().any(|c| c.breaking);
        let has_feat = commits.iter().any(|c| c.commit_type == "feat");
        let has_fix = commits.iter().any(|c| c.commit_type == "fix");

        if has_breaking {
            "breaking changes".to_string()
        } else if has_feat {
            format!(
                "{} new feature(s)",
                commits.iter().filter(|c| c.commit_type == "feat").count()
            )
        } else if has_fix {
            format!(
                "{} bug fix(es)",
                commits.iter().filter(|c| c.commit_type == "fix").count()
            )
        } else {
            format!("{} commit(s)", commits.len())
        }
    }

    fn update_crate_version(&self, crate_name: &str, new_version: &Version) -> Result<()> {
        let crate_info = self.graph.get_crate(crate_name)?;
        let cargo_toml_path = crate_info.path.join("Cargo.toml");

        let content = std::fs::read_to_string(&cargo_toml_path).into_diagnostic()?;
        let mut doc = content
            .parse::<toml_edit::DocumentMut>()
            .into_diagnostic()?;

        doc["package"]["version"] = toml_edit::value(new_version.to_string());

        std::fs::write(&cargo_toml_path, doc.to_string()).into_diagnostic()?;

        Ok(())
    }

    fn update_dependency_versions(&self, crate_name: &str, new_version: &Version) -> Result<()> {
        let dependents = self.graph.get_dependents(crate_name)?;

        for dep_name in dependents {
            let dep_info = self.graph.get_crate(&dep_name)?;
            let cargo_toml_path = dep_info.path.join("Cargo.toml");

            let content = std::fs::read_to_string(&cargo_toml_path).into_diagnostic()?;
            let mut doc = content
                .parse::<toml_edit::DocumentMut>()
                .into_diagnostic()?;

            // Update in [dependencies] if present
            if let Some(deps) = doc.get_mut("dependencies") {
                if let Some(dep) = deps.get_mut(crate_name) {
                    if let Some(table) = dep.as_table_like_mut() {
                        table.insert("version", toml_edit::value(new_version.to_string()));
                    }
                }
            }

            // Update in [dev-dependencies] if present
            if let Some(deps) = doc.get_mut("dev-dependencies") {
                if let Some(dep) = deps.get_mut(crate_name) {
                    if let Some(table) = dep.as_table_like_mut() {
                        table.insert("version", toml_edit::value(new_version.to_string()));
                    }
                }
            }

            std::fs::write(&cargo_toml_path, doc.to_string()).into_diagnostic()?;
        }

        Ok(())
    }

    fn generate_commit_message(&self, plan: &ReleasePlan) -> String {
        let mut msg = String::new();

        if plan.items.len() == 1 {
            let item = &plan.items[0];
            msg.push_str(&format!(
                "release({}): v{}\n\n",
                item.name, item.new_version
            ));
        } else {
            msg.push_str(&format!(
                "release: {} and {} dependent(s)\n\n",
                plan.primary_crate,
                plan.items.len() - 1
            ));
        }

        msg.push_str("Released crates:\n");
        for item in &plan.items {
            msg.push_str(&format!(
                "- {} {} → {}\n",
                item.name, item.current_version, item.new_version
            ));
        }

        msg
    }

    fn git_add_all(&self) -> Result<()> {
        let output = Command::new("git")
            .args(["add", "-A"])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            bail!(
                "Failed to stage changes: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        Ok(())
    }

    fn git_commit(&self, message: &str) -> Result<()> {
        let output = Command::new("git")
            .args(["commit", "-m", message])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            bail!(
                "Failed to create commit: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        Ok(())
    }

    fn git_tag(&self, tag: &str) -> Result<()> {
        let output = Command::new("git")
            .args(["tag", tag])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            bail!(
                "Failed to create tag: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        Ok(())
    }
}
