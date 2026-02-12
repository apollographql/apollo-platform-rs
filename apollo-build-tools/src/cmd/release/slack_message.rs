//! Generate Slack notification message for a release
//!
//! This command generates a beautifully formatted Slack message announcing
//! a release, including all crates, versions, changelogs, and links.

use crate::cmd::info::extract_version_section;
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::release_plan::create_release_plan_from_git;
use crate::services::Context;
use crate::version::tag_name;
use crate::workspace::Workspace;
use clap::Args;
use miette::{Result, bail};

/// Generate a Slack notification message for a release (CI only)
///
/// Outputs a formatted message suitable for posting to Slack.
/// Used by CI after GitHub releases are created.
#[derive(Args)]
pub(crate) struct SlackMessageCmd {
    /// Release branch name (e.g., release/apollo-errors@0.2.0)
    /// If not specified, detects from current git branch.
    pub branch: Option<String>,

    /// GitHub repository URL (e.g., `https://github.com/apollographql/apollo-platform-rs`)
    #[arg(long, env = "GITHUB_REPOSITORY_URL")]
    pub repo_url: Option<String>,

    /// Documentation URL (e.g., `https://apollographql.github.io/apollo-platform-rs`)
    #[arg(long, env = "DOCS_URL")]
    pub docs_url: Option<String>,
}

impl SlackMessageCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => {
                let branch = ctx.git.current_branch()?;
                if branch.is_empty() || branch == "HEAD" {
                    bail!("Not on a branch (detached HEAD). Please specify a branch name.");
                }
                branch
            }
        };

        // Parse branch name, handling -final suffix
        let base_branch = branch
            .strip_suffix("-final")
            .or_else(|| branch.strip_suffix("-rc"))
            .unwrap_or(&branch);

        let info = ReleaseBranchInfo::parse(base_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        // Load workspace and create release plan
        let workspace = Workspace::load_from_metadata(ctx)?;
        let plan = create_release_plan_from_git(
            &workspace,
            &info.primary_crate,
            &*ctx.git,
            "origin/main",
        )?;

        // Filter out proc macros
        let releases: Vec<_> = plan
            .releases
            .iter()
            .filter(|release| {
                workspace
                    .get_crate(&release.name)
                    .is_some_and(|c| !c.is_proc_macro)
            })
            .collect();

        if releases.is_empty() {
            bail!("No crates to announce (all are proc macros)");
        }

        // Get repo URL for links
        let repo_url = self
            .repo_url
            .clone()
            .or_else(|| {
                std::env::var("GITHUB_SERVER_URL").ok().and_then(|server| {
                    std::env::var("GITHUB_REPOSITORY")
                        .ok()
                        .map(|repo| format!("{}/{}", server, repo))
                })
            })
            .unwrap_or_else(|| workspace.repository.clone());

        // Get docs URL (derive from repo URL if not specified)
        let docs_url = self.docs_url.clone().or_else(|| {
            // Try to derive from GitHub repo: org/repo -> org.github.io/repo
            if repo_url.contains("github.com") {
                let parts: Vec<&str> = repo_url.trim_end_matches('/').split('/').collect();
                if parts.len() >= 2 {
                    let org = parts[parts.len() - 2];
                    let repo = parts[parts.len() - 1];
                    return Some(format!("https://{}.github.io/{}", org, repo));
                }
            }
            None
        });

        // Build the message
        let message =
            self.format_message(ctx, &workspace, &releases, &repo_url, docs_url.as_deref());

        // Output just the message (for CI to capture)
        println!("{}", message);

        Ok(())
    }

    fn format_message(
        &self,
        ctx: &Context,
        workspace: &Workspace,
        releases: &[&crate::release_plan::CrateRelease],
        repo_url: &str,
        docs_url: Option<&str>,
    ) -> String {
        let mut lines = Vec::new();

        for release in releases {
            let tag = tag_name(&release.name, &release.new_version);
            let release_url = format!("{}/releases/tag/{}", repo_url, urlencoding::encode(&tag));

            // Header for this release
            lines.push(format!(
                "🚀 *<{}|{} v{}>*",
                release_url, release.name, release.new_version
            ));

            // Get and format changelog
            let changelog = self.get_changelog(
                ctx,
                workspace,
                &release.name,
                &release.new_version.to_string(),
            );
            if !changelog.is_empty() {
                let slack_changelog = markdown_to_slack(&changelog);
                lines.push(slack_changelog);
            }

            // Add docs link if available
            if let Some(base_url) = docs_url {
                // Crate names use underscores in docs URLs
                let crate_docs_name = release.name.replace('-', "_");
                let docs_link = format!("{}/{}/", base_url, crate_docs_name);
                lines.push(format!("📚 <{}|Documentation>", docs_link));
            }

            lines.push(String::new()); // Blank line between releases
        }

        // Remove trailing blank line
        if lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }

        lines.join("\n")
    }

    /// Get the changelog section for a crate/version
    fn get_changelog(
        &self,
        ctx: &Context,
        workspace: &Workspace,
        crate_name: &str,
        version: &str,
    ) -> String {
        let workspace_root = ctx.workspace_root();

        let crate_info = match workspace.get_crate(crate_name) {
            Some(info) => info,
            None => return String::new(),
        };

        let changelog_path = workspace_root.join(&crate_info.path).join("CHANGELOG.md");
        if !ctx.fs.exists(&changelog_path) {
            return String::new();
        }

        let content = match ctx.fs.read(&changelog_path) {
            Ok(c) => c,
            Err(_) => return String::new(),
        };

        extract_version_section(&content, version).unwrap_or_default()
    }
}

/// Convert GitHub-flavored markdown to Slack mrkdwn format
fn markdown_to_slack(md: &str) -> String {
    let mut result = String::new();

    for line in md.lines() {
        let converted = convert_line(line);
        result.push_str(&converted);
        result.push('\n');
    }

    // Trim trailing newline
    result.trim_end().to_string()
}

fn convert_line(line: &str) -> String {
    let line = line.trim();

    // Skip version headers (already shown in the release title)
    if line.starts_with("## ") || line.starts_with("# ") {
        return String::new();
    }

    // Convert ### headers to bold
    if let Some(header) = line.strip_prefix("### ") {
        return format!("*{}*", header);
    }

    // Convert list items with links
    // - text ([#123](url)) -> • text (<url|#123>)
    if let Some(item) = line.strip_prefix("- ") {
        let converted = convert_inline_formatting(item);
        return format!("  • {}", converted);
    }

    convert_inline_formatting(line)
}

fn convert_inline_formatting(text: &str) -> String {
    let mut result = text.to_string();

    // Convert markdown links [text](url) to Slack links <url|text>
    let link_re = regex::Regex::new(r"\[([^\]]+)\]\(([^)]+)\)").unwrap();
    result = link_re.replace_all(&result, "<$2|$1>").to_string();

    // Convert **bold** to *bold* (Slack uses single asterisks)
    let bold_re = regex::Regex::new(r"\*\*([^*]+)\*\*").unwrap();
    result = bold_re.replace_all(&result, "*$1*").to_string();

    // Convert `code` to `code` (same in Slack, no change needed)
    // Convert _italic_ to _italic_ (same in Slack, no change needed)

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_markdown_to_slack_headers() {
        let md = "### Added\n- New feature";
        let slack = markdown_to_slack(md);
        assert!(slack.contains("*Added*"));
        assert!(slack.contains("• New feature"));
    }

    #[test]
    fn test_markdown_to_slack_links() {
        let md = "- Fix bug ([#123](https://github.com/org/repo/pull/123))";
        let slack = markdown_to_slack(md);
        assert!(slack.contains("<https://github.com/org/repo/pull/123|#123>"));
    }

    #[test]
    fn test_markdown_to_slack_bold() {
        let md = "This is **important**";
        let slack = markdown_to_slack(md);
        assert_eq!(slack, "This is *important*");
    }

    #[test]
    fn test_markdown_to_slack_skips_version_header() {
        let md = "## 0.2.0\n\n### Added\n- Feature";
        let slack = markdown_to_slack(md);
        assert!(!slack.contains("0.2.0"));
        assert!(slack.contains("*Added*"));
    }
}
