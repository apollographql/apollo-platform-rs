//! Generate Slack notification message for a release
//!
//! This command generates a beautifully formatted Slack message announcing
//! a release, including all crates, versions, and links to GitHub releases.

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

        // Build the message
        let message = self.format_message(&releases, &repo_url);

        // Output just the message (for CI to capture)
        println!("{}", message);

        Ok(())
    }

    fn format_message(
        &self,
        releases: &[&crate::release_plan::CrateRelease],
        repo_url: &str,
    ) -> String {
        let primary = &releases[0];
        let primary_tag = tag_name(&primary.name, &primary.new_version);

        // Single crate release
        if releases.len() == 1 {
            let release_url = format!(
                "{}/releases/tag/{}",
                repo_url,
                urlencoding::encode(&primary_tag)
            );
            return format!(
                "🚀 *{}* `v{}` has been released!\n\n<{}|View Release Notes>",
                primary.name, primary.new_version, release_url
            );
        }

        // Multi-crate release
        let mut lines = vec![format!(
            "🚀 *{}* `v{}` has been released!",
            primary.name, primary.new_version
        )];

        // Add other crates
        if releases.len() > 1 {
            lines.push(String::new());
            lines.push("📦 *Also released:*".to_string());
            for release in releases.iter().skip(1) {
                let tag = tag_name(&release.name, &release.new_version);
                let url = format!("{}/releases/tag/{}", repo_url, urlencoding::encode(&tag));
                lines.push(format!(
                    "  • <{}|{} v{}>",
                    url, release.name, release.new_version
                ));
            }
        }

        // Add primary release link
        let primary_url = format!(
            "{}/releases/tag/{}",
            repo_url,
            urlencoding::encode(&primary_tag)
        );
        lines.push(String::new());
        lines.push(format!("<{}|View Release Notes>", primary_url));

        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commits::BumpLevel;
    use crate::release_plan::{CrateRelease, ReleaseReason};
    use semver::Version;

    #[test]
    fn test_format_single_release() {
        let cmd = SlackMessageCmd {
            branch: None,
            repo_url: None,
        };

        let release = CrateRelease {
            name: "apollo-errors".to_string(),
            current_version: Version::new(0, 1, 0),
            new_version: Version::new(0, 2, 0),
            bump_type: BumpLevel::Minor,
            reason: ReleaseReason::FirstRelease { commits: vec![] },
        };

        let message = cmd.format_message(&[&release], "https://github.com/test/repo");

        assert!(message.contains("🚀 *apollo-errors* `v0.2.0` has been released!"));
        assert!(message.contains("View Release Notes"));
        assert!(message.contains("apollo-errors%400.2.0"));
    }

    #[test]
    fn test_format_multi_release() {
        let cmd = SlackMessageCmd {
            branch: None,
            repo_url: None,
        };

        let primary = CrateRelease {
            name: "apollo-errors".to_string(),
            current_version: Version::new(0, 1, 0),
            new_version: Version::new(0, 2, 0),
            bump_type: BumpLevel::Minor,
            reason: ReleaseReason::FirstRelease { commits: vec![] },
        };

        let secondary = CrateRelease {
            name: "apollo-errors-derive".to_string(),
            current_version: Version::new(0, 1, 0),
            new_version: Version::new(0, 2, 0),
            bump_type: BumpLevel::Minor,
            reason: ReleaseReason::FirstRelease { commits: vec![] },
        };

        let message = cmd.format_message(&[&primary, &secondary], "https://github.com/test/repo");

        assert!(message.contains("🚀 *apollo-errors* `v0.2.0` has been released!"));
        assert!(message.contains("Also released:"));
        assert!(message.contains("apollo-errors-derive v0.2.0"));
    }
}
