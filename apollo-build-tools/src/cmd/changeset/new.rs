//! AI-powered changeset generation with template fallback

use crate::core::services::Context;
use crate::core::{ai, git, interactive, semver};
use crate::workspace::Workspace;
use clap::Args;
use miette::{IntoDiagnostic, Result, bail};
use std::path::Path;

/// The base prompt for changeset generation, embedded at compile time
const CHANGESET_PROMPT: &str = include_str!("../../prompts/changeset.md");

/// Template changeset when AI is not available
const CHANGESET_TEMPLATE: &str = r#"---
type: feat
description: TODO: describe your change
---

TODO: Add more details about your change here (optional).

Valid types: feat, fix, docs, style, refactor, perf, test, build, ci, chore, revert
Add ! after the type for breaking changes (e.g., feat!)
"#;

#[derive(Args)]
pub struct NewCmd {
    /// Name of the crate (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Base ref to compare against
    #[arg(long, default_value = "origin/main")]
    pub base: String,

    /// Filename for the changeset (auto-generated if not specified)
    #[arg(long)]
    pub filename: Option<String>,

    /// Skip AI and create a template changeset
    #[arg(long)]
    pub no_ai: bool,
}

impl NewCmd {
    pub fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root)? {
                Some(name) => name,
                None => bail!("No crate specified. Usage: changeset new <CRATE>"),
            },
        };

        // Validate crate exists and get its path
        let workspace = Workspace::load(workspace_root)?;
        let crate_info = workspace
            .get_crate(&crate_name)
            .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", crate_name))?;
        let full_crate_path = workspace_root.join(&crate_info.path);

        // Generate the changeset entry (AI or template)
        let (entry, used_ai) = if self.no_ai {
            (CHANGESET_TEMPLATE.to_string(), false)
        } else {
            self.generate_with_ai_fallback(workspace_root, &full_crate_path, &crate_name)?
        };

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

        // Create changesets directory and write file
        let changesets_dir = full_crate_path.join("changesets");
        std::fs::create_dir_all(&changesets_dir).into_diagnostic()?;

        let output_path = changesets_dir.join(&filename);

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

        if used_ai {
            println!("Next steps:");
            println!("  1. Review and edit the changeset if needed");
            println!("  2. Commit with your changes");
        } else {
            println!("Template changeset created. Please edit the file to:");
            println!("  1. Set the correct type (feat, fix, etc.)");
            println!("  2. Write a description of your change");
            println!("  3. Remove the placeholder comments");
            println!("  4. Commit with your changes");
        }

        Ok(())
    }

    /// Try to generate with AI, fall back to template if AI is not available
    fn generate_with_ai_fallback(
        &self,
        workspace_root: &Path,
        full_crate_path: &Path,
        crate_name: &str,
    ) -> Result<(String, bool)> {
        // Get the diff
        println!("Analyzing changes from {} to current state...", self.base);
        let diff = git::get_diff_for_path(workspace_root, &self.base, full_crate_path)?;

        if diff.is_empty() {
            bail!("No changes detected in {} since {}", crate_name, self.base);
        }

        // Check if AI is available
        match ai::detect_ai_cli() {
            Ok(_) => {
                // AI is available, try to generate
                let commits = git::get_commits(workspace_root, &self.base, Some(full_crate_path))?;
                let semver_result = semver::check_crate(workspace_root, crate_name)?;
                let prompt = build_prompt(&diff, &commits, &semver_result);

                match ai::run_prompt(workspace_root, &prompt) {
                    Ok(entry) => Ok((entry, true)),
                    Err(e) => {
                        eprintln!("AI generation failed: {}", e);
                        eprintln!("Falling back to template...\n");
                        Ok((CHANGESET_TEMPLATE.to_string(), false))
                    }
                }
            }
            Err(_) => {
                println!("No AI CLI available, creating template changeset...\n");
                Ok((CHANGESET_TEMPLATE.to_string(), false))
            }
        }
    }
}

fn build_prompt(diff: &str, commits: &str, semver_result: &semver::SemverResult) -> String {
    let mut prompt = CHANGESET_PROMPT.to_string();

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

    prompt.push_str("\n\nGenerate a changeset entry for these changes.");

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
