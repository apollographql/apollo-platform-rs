//! AI-powered changelog entry generation

use crate::core::{ai, git, interactive, semver};
use crate::workspace::Workspace;
use clap::Args;
use miette::{bail, IntoDiagnostic, Result};
use std::path::Path;

/// The base prompt for changelog generation, embedded at compile time
const CHANGELOG_PROMPT: &str = include_str!("../../prompts/changelog.md");

#[derive(Args)]
pub struct GenerateCmd {
    /// Name of the crate (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Base ref to compare against
    #[arg(long, default_value = "origin/main")]
    pub base: String,

    /// Filename for the changelog entry (auto-generated if not specified)
    #[arg(long)]
    pub filename: Option<String>,
}

impl GenerateCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root)? {
                Some(name) => name,
                None => bail!("No crate specified. Usage: changelog generate <CRATE>"),
            },
        };

        // Validate crate exists and get its path
        let workspace = Workspace::load(workspace_root)?;
        let crate_info = workspace
            .get_crate(&crate_name)
            .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", crate_name))?;
        let full_crate_path = workspace_root.join(&crate_info.path);

        // Get the diff
        println!("Analyzing changes from {} to current state...", self.base);
        let diff = git::get_diff_for_path(workspace_root, &self.base, &full_crate_path)?;

        if diff.is_empty() {
            bail!("No changes detected in {} since {}", crate_name, self.base);
        }

        // Get commit messages for context
        let commits = git::get_commits(workspace_root, &self.base, Some(&full_crate_path))?;

        // Check release status and run semver-checks if needed
        let semver_result = semver::check_crate(workspace_root, &crate_name)?;

        // Build the prompt
        let prompt = build_prompt(&diff, &commits, &semver_result);

        // Generate entry using AI
        let entry = ai::run_prompt(workspace_root, &prompt)?;

        // Determine filename
        let filename = match &self.filename {
            Some(f) => f.clone(),
            None => generate_filename(&entry),
        };
        let filename = if filename.ends_with(".md") {
            filename
        } else {
            format!("{}.md", filename)
        };

        // Create changelog directory and write file
        let changelog_dir = full_crate_path.join("changelogs");
        std::fs::create_dir_all(&changelog_dir).into_diagnostic()?;

        let output_path = changelog_dir.join(&filename);

        // Check if file exists
        if output_path.exists() {
            bail!(
                "File already exists: {}\nUse --filename to specify a different name",
                output_path.display()
            );
        }

        std::fs::write(&output_path, &entry).into_diagnostic()?;

        // Stage the file
        git::add_file(workspace_root, &output_path)?;

        println!("\nCreated and staged: {}", output_path.display());
        println!("\n--- Content ---");
        println!("{}", entry);
        println!("---------------\n");
        println!("Next steps:");
        println!("  1. Review and edit the entry if needed");
        println!("  2. Commit with your changes");

        Ok(())
    }
}

fn build_prompt(diff: &str, commits: &str, semver_result: &semver::SemverResult) -> String {
    let mut prompt = CHANGELOG_PROMPT.to_string();

    // Add release status section
    prompt.push_str("\n\n---\n\n## Release Status\n\n");

    if !semver_result.is_released {
        prompt.push_str(
            "This package has **NOT been released yet**. \
             API changes are NOT breaking changes. Do not use `!` for API changes.",
        );
    } else {
        let tag = semver_result.latest_tag.as_deref().unwrap_or("unknown");
        prompt.push_str(&format!(
            "This package **has been released** (latest: {}).",
            tag
        ));

        // Add semver results
        prompt.push_str("\n\n## Semver Check Results\n\n");

        if semver_result.has_breaking_changes {
            prompt.push_str(
                "cargo-semver-checks **DETECTED BREAKING API CHANGES**. \
                 You MUST use `!` to mark this as a breaking change.\n\n\
                 Breaking changes detected:\n```\n",
            );
            if let Some(ref output) = semver_result.output {
                prompt.push_str(output);
            }
            prompt.push_str("\n```");
        } else {
            prompt.push_str(
                "cargo-semver-checks found **NO breaking API changes**. \
                 Do not use `!` unless you know of behavioral breaking changes \
                 not detected by the tool.",
            );
        }
    }

    // Add diff
    prompt.push_str("\n\n---\n\n");
    prompt.push_str("Here is the git diff to analyze:\n\n```diff\n");
    prompt.push_str(diff);
    prompt.push_str("\n```");

    // Add commits if any
    if !commits.trim().is_empty() {
        prompt.push_str("\n\nCommits included in this change:\n```\n");
        prompt.push_str(commits);
        prompt.push_str("\n```");
    }

    prompt.push_str("\n\nGenerate a changelog entry for these changes.");

    prompt
}

fn generate_filename(entry: &str) -> String {
    let desc = extract_description_from_frontmatter(entry).unwrap_or_default();

    let sanitized = desc
        .to_lowercase()
        .replace(' ', "-")
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-')
        .take(50)
        .collect::<String>();

    if sanitized.is_empty() {
        format!("change-{}", chrono::Utc::now().timestamp())
    } else {
        sanitized
    }
}

/// Extract description from YAML frontmatter format
fn extract_description_from_frontmatter(entry: &str) -> Option<String> {
    if !entry.starts_with("---") {
        return None;
    }

    // Find the description field in frontmatter
    for line in entry.lines().skip(1) {
        if line == "---" {
            break;
        }
        if let Some(desc) = line.strip_prefix("description:") {
            return Some(desc.trim().to_string());
        }
    }

    None
}
