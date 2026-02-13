//! Generate and post Slack notification messages for a release
//!
//! This command generates beautifully formatted Slack messages announcing
//! a release, including all crates, versions, changelogs, and links.
//! It can either print the messages or post them directly to Slack.

use crate::cmd::info::extract_version_section;
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::release_plan::create_release_plan_from_git;
use crate::services::Context;
use crate::version::tag_name;
use crate::workspace::Workspace;
use clap::Args;
use miette::{IntoDiagnostic, Result, bail};

/// Generate and optionally post Slack notification messages for a release
///
/// By default, posts messages directly to Slack using the SLACK_WEBHOOK_URL
/// environment variable. Use --dry-run to print messages without posting.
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

    /// Slack webhook URL for posting messages
    #[arg(long, env = "SLACK_WEBHOOK_URL")]
    pub webhook_url: Option<String>,

    /// Print messages without posting to Slack
    #[arg(long)]
    pub dry_run: bool,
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

        // Build messages for each release
        let messages =
            self.format_messages(ctx, &workspace, &releases, &repo_url, docs_url.as_deref());

        if self.dry_run {
            // Print messages without posting
            for (i, message) in messages.iter().enumerate() {
                if i > 0 {
                    println!("\n---\n");
                }
                println!("{}", message);
            }
        } else {
            // Post to Slack
            let webhook_url = self
                .webhook_url
                .as_ref()
                .ok_or_else(|| miette::miette!("SLACK_WEBHOOK_URL environment variable not set"))?;

            for message in &messages {
                self.post_to_slack(webhook_url, message)?;
                println!("Posted: {}", message.lines().next().unwrap_or("(empty)"));
            }
        }

        Ok(())
    }

    fn post_to_slack(&self, webhook_url: &str, message: &str) -> Result<()> {
        let payload = serde_json::json!({ "text": message });

        let response = ureq::post(webhook_url)
            .header("Content-Type", "application/json")
            .send_json(&payload)
            .into_diagnostic()?;

        if response.status() != 200 {
            bail!(
                "Slack webhook returned status {}: {}",
                response.status(),
                response.into_body().read_to_string().into_diagnostic()?
            );
        }

        Ok(())
    }

    fn format_messages(
        &self,
        ctx: &Context,
        workspace: &Workspace,
        releases: &[&crate::release_plan::CrateRelease],
        repo_url: &str,
        docs_url: Option<&str>,
    ) -> Vec<String> {
        releases
            .iter()
            .map(|release| self.format_single_message(ctx, workspace, release, repo_url, docs_url))
            .collect()
    }

    fn format_single_message(
        &self,
        ctx: &Context,
        workspace: &Workspace,
        release: &crate::release_plan::CrateRelease,
        repo_url: &str,
        docs_url: Option<&str>,
    ) -> String {
        let mut lines = Vec::new();

        let tag = tag_name(&release.name, &release.new_version);
        let release_url = format!("{}/releases/tag/{}", repo_url, urlencoding::encode(&tag));

        // Header for this release
        lines.push(format!(
            "*<{}|{} v{}>*",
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

    // Convert ### and #### headers to bold
    if let Some(header) = line.strip_prefix("#### ") {
        return format!("*{}*", header);
    }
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
    use crate::release_plan::CrateRelease;
    use crate::services::{
        Context, FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps,
        FakeSemverOps,
    };
    use crate::workspace::CrateInfo;
    use semver::Version;

    fn test_context(fs: FakeFileOps) -> Context {
        Context::test_with_all_fakes(
            FakeGitOps::new(),
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
    }

    // === markdown_to_slack tests ===

    #[test]
    fn test_markdown_to_slack_headers() {
        let md = "### Added\n- New feature";
        let slack = markdown_to_slack(md);
        assert!(slack.contains("*Added*"));
        assert!(slack.contains("• New feature"));
    }

    #[test]
    fn test_markdown_to_slack_h4_headers() {
        let md = "#### Initial release\n\nSome description";
        let slack = markdown_to_slack(md);
        assert!(slack.contains("*Initial release*"));
        assert!(!slack.contains("####"));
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

    #[test]
    fn test_markdown_to_slack_skips_h1_header() {
        let md = "# Changelog\n\n### Added\n- Feature";
        let slack = markdown_to_slack(md);
        assert!(!slack.contains("Changelog"));
        assert!(slack.contains("*Added*"));
    }

    #[test]
    fn test_markdown_to_slack_multiple_list_items() {
        let md = "### Changed\n- First change\n- Second change\n- Third change";
        let slack = markdown_to_slack(md);
        assert!(slack.contains("*Changed*"));
        assert!(slack.contains("  • First change"));
        assert!(slack.contains("  • Second change"));
        assert!(slack.contains("  • Third change"));
    }

    #[test]
    fn test_markdown_to_slack_empty_input() {
        let slack = markdown_to_slack("");
        assert_eq!(slack, "");
    }

    #[test]
    fn test_markdown_to_slack_preserves_code() {
        let md = "Use `cargo build` to compile";
        let slack = markdown_to_slack(md);
        assert!(slack.contains("`cargo build`"));
    }

    #[test]
    fn test_markdown_to_slack_preserves_italic() {
        let md = "This is _emphasized_ text";
        let slack = markdown_to_slack(md);
        assert!(slack.contains("_emphasized_"));
    }

    // === convert_line tests ===

    #[test]
    fn test_convert_line_plain_text() {
        let result = convert_line("Just some plain text");
        assert_eq!(result, "Just some plain text");
    }

    #[test]
    fn test_convert_line_h3_header() {
        let result = convert_line("### Features");
        assert_eq!(result, "*Features*");
    }

    #[test]
    fn test_convert_line_h4_header() {
        let result = convert_line("#### Bug Fixes");
        assert_eq!(result, "*Bug Fixes*");
    }

    #[test]
    fn test_convert_line_h2_skipped() {
        let result = convert_line("## 1.0.0");
        assert_eq!(result, "");
    }

    #[test]
    fn test_convert_line_h1_skipped() {
        let result = convert_line("# Changelog");
        assert_eq!(result, "");
    }

    #[test]
    fn test_convert_line_list_item() {
        let result = convert_line("- Added new feature");
        assert_eq!(result, "  • Added new feature");
    }

    #[test]
    fn test_convert_line_list_item_with_link() {
        let result = convert_line("- Fix issue ([#42](https://example.com/42))");
        assert_eq!(result, "  • Fix issue (<https://example.com/42|#42>)");
    }

    #[test]
    fn test_convert_line_trims_whitespace() {
        let result = convert_line("   ### Padded Header   ");
        assert_eq!(result, "*Padded Header*");
    }

    // === convert_inline_formatting tests ===

    #[test]
    fn test_convert_inline_formatting_link() {
        let result = convert_inline_formatting("See [docs](https://example.com)");
        assert_eq!(result, "See <https://example.com|docs>");
    }

    #[test]
    fn test_convert_inline_formatting_multiple_links() {
        let result =
            convert_inline_formatting("Check [one](https://one.com) and [two](https://two.com)");
        assert_eq!(
            result,
            "Check <https://one.com|one> and <https://two.com|two>"
        );
    }

    #[test]
    fn test_convert_inline_formatting_bold() {
        let result = convert_inline_formatting("This is **bold** text");
        assert_eq!(result, "This is *bold* text");
    }

    #[test]
    fn test_convert_inline_formatting_multiple_bold() {
        let result = convert_inline_formatting("**One** and **two**");
        assert_eq!(result, "*One* and *two*");
    }

    #[test]
    fn test_convert_inline_formatting_link_and_bold() {
        let result =
            convert_inline_formatting("**Important**: See [link](https://example.com) for info");
        assert_eq!(
            result,
            "*Important*: See <https://example.com|link> for info"
        );
    }

    #[test]
    fn test_convert_inline_formatting_no_change() {
        let result = convert_inline_formatting("Plain text without formatting");
        assert_eq!(result, "Plain text without formatting");
    }

    // === format_single_message tests ===

    fn make_release(name: &str, current: Version, new: Version) -> CrateRelease {
        use crate::commits::BumpLevel;
        use crate::release_plan::ReleaseReason;

        CrateRelease {
            name: name.to_string(),
            current_version: current,
            new_version: new,
            bump_type: BumpLevel::Minor,
            reason: ReleaseReason::HasChanges { commits: vec![] },
        }
    }

    #[test]
    fn test_format_single_message_basic() {
        let ctx = test_context(FakeFileOps::new());
        let workspace = Workspace::from_crates(
            "https://github.com/org/repo",
            vec![CrateInfo::new(
                "my-crate",
                Version::new(1, 0, 0),
                "my-crate",
            )],
        );
        let release = make_release("my-crate", Version::new(0, 9, 0), Version::new(1, 0, 0));

        let cmd = SlackMessageCmd {
            branch: None,
            repo_url: None,
            docs_url: None,
            webhook_url: None,
            dry_run: true,
        };

        let message = cmd.format_single_message(
            &ctx,
            &workspace,
            &release,
            "https://github.com/org/repo",
            None,
        );

        assert!(message.contains(
            "*<https://github.com/org/repo/releases/tag/my-crate%401.0.0|my-crate v1.0.0>*"
        ));
    }

    #[test]
    fn test_format_single_message_with_docs_url() {
        let ctx = test_context(FakeFileOps::new());
        let workspace = Workspace::from_crates(
            "https://github.com/org/repo",
            vec![CrateInfo::new(
                "my-crate",
                Version::new(1, 0, 0),
                "my-crate",
            )],
        );
        let release = make_release("my-crate", Version::new(0, 9, 0), Version::new(1, 0, 0));

        let cmd = SlackMessageCmd {
            branch: None,
            repo_url: None,
            docs_url: Some("https://docs.example.com".to_string()),
            webhook_url: None,
            dry_run: true,
        };

        let message = cmd.format_single_message(
            &ctx,
            &workspace,
            &release,
            "https://github.com/org/repo",
            Some("https://docs.example.com"),
        );

        // Docs link should use underscores
        assert!(message.contains("📚 <https://docs.example.com/my_crate/|Documentation>"));
    }

    #[test]
    fn test_format_single_message_with_changelog() {
        let changelog = "## 1.0.0\n\n### Added\n- New feature\n";
        let fs = FakeFileOps::with_files([("/test/workspace/my-crate/CHANGELOG.md", changelog)]);
        let ctx = test_context(fs);
        let workspace = Workspace::from_crates(
            "https://github.com/org/repo",
            vec![CrateInfo::new(
                "my-crate",
                Version::new(1, 0, 0),
                "my-crate",
            )],
        );
        let release = make_release("my-crate", Version::new(0, 9, 0), Version::new(1, 0, 0));

        let cmd = SlackMessageCmd {
            branch: None,
            repo_url: None,
            docs_url: None,
            webhook_url: None,
            dry_run: true,
        };

        let message = cmd.format_single_message(
            &ctx,
            &workspace,
            &release,
            "https://github.com/org/repo",
            None,
        );

        assert!(message.contains("*Added*"));
        assert!(message.contains("• New feature"));
    }

    // === format_messages tests ===

    #[test]
    fn test_format_messages_multiple_releases() {
        let ctx = test_context(FakeFileOps::new());
        let workspace = Workspace::from_crates(
            "https://github.com/org/repo",
            vec![
                CrateInfo::new("crate-a", Version::new(1, 0, 0), "crate-a"),
                CrateInfo::new("crate-b", Version::new(2, 0, 0), "crate-b"),
            ],
        );
        let release_a = make_release("crate-a", Version::new(0, 9, 0), Version::new(1, 0, 0));
        let release_b = make_release("crate-b", Version::new(1, 0, 0), Version::new(2, 0, 0));
        let releases: Vec<&CrateRelease> = vec![&release_a, &release_b];

        let cmd = SlackMessageCmd {
            branch: None,
            repo_url: None,
            docs_url: None,
            webhook_url: None,
            dry_run: true,
        };

        let messages = cmd.format_messages(
            &ctx,
            &workspace,
            &releases,
            "https://github.com/org/repo",
            None,
        );

        assert_eq!(messages.len(), 2);
        assert!(messages[0].contains("crate-a v1.0.0"));
        assert!(messages[1].contains("crate-b v2.0.0"));
    }

    // === get_changelog tests ===

    #[test]
    fn test_get_changelog_file_exists() {
        let changelog = "## 1.0.0\n\n### Added\n- Feature one\n- Feature two\n";
        let fs = FakeFileOps::with_files([("/test/workspace/my-crate/CHANGELOG.md", changelog)]);
        let ctx = test_context(fs);
        let workspace = Workspace::from_crates(
            "https://github.com/org/repo",
            vec![CrateInfo::new(
                "my-crate",
                Version::new(1, 0, 0),
                "my-crate",
            )],
        );

        let cmd = SlackMessageCmd {
            branch: None,
            repo_url: None,
            docs_url: None,
            webhook_url: None,
            dry_run: true,
        };

        let result = cmd.get_changelog(&ctx, &workspace, "my-crate", "1.0.0");
        assert!(result.contains("### Added"));
        assert!(result.contains("- Feature one"));
    }

    #[test]
    fn test_get_changelog_file_missing() {
        let ctx = test_context(FakeFileOps::new());
        let workspace = Workspace::from_crates(
            "https://github.com/org/repo",
            vec![CrateInfo::new(
                "my-crate",
                Version::new(1, 0, 0),
                "my-crate",
            )],
        );

        let cmd = SlackMessageCmd {
            branch: None,
            repo_url: None,
            docs_url: None,
            webhook_url: None,
            dry_run: true,
        };

        let result = cmd.get_changelog(&ctx, &workspace, "my-crate", "1.0.0");
        assert!(result.is_empty());
    }

    #[test]
    fn test_get_changelog_crate_not_found() {
        let ctx = test_context(FakeFileOps::new());
        let workspace = Workspace::from_crates(
            "https://github.com/org/repo",
            vec![CrateInfo::new(
                "other-crate",
                Version::new(1, 0, 0),
                "other-crate",
            )],
        );

        let cmd = SlackMessageCmd {
            branch: None,
            repo_url: None,
            docs_url: None,
            webhook_url: None,
            dry_run: true,
        };

        let result = cmd.get_changelog(&ctx, &workspace, "nonexistent", "1.0.0");
        assert!(result.is_empty());
    }

    #[test]
    fn test_get_changelog_version_not_found() {
        let changelog = "## 2.0.0\n\n### Added\n- Feature for 2.0\n";
        let fs = FakeFileOps::with_files([("/test/workspace/my-crate/CHANGELOG.md", changelog)]);
        let ctx = test_context(fs);
        let workspace = Workspace::from_crates(
            "https://github.com/org/repo",
            vec![CrateInfo::new(
                "my-crate",
                Version::new(1, 0, 0),
                "my-crate",
            )],
        );

        let cmd = SlackMessageCmd {
            branch: None,
            repo_url: None,
            docs_url: None,
            webhook_url: None,
            dry_run: true,
        };

        // Looking for 1.0.0 but only 2.0.0 exists
        let result = cmd.get_changelog(&ctx, &workspace, "my-crate", "1.0.0");
        assert!(result.is_empty());
    }

    // === Edge cases ===

    #[test]
    fn test_markdown_to_slack_nested_formatting() {
        // Bold inside a link description
        let md = "- Check [**important** docs](https://example.com)";
        let slack = markdown_to_slack(md);
        // The bold inside link should still be converted
        assert!(slack.contains("<https://example.com|*important* docs>"));
    }

    #[test]
    fn test_markdown_to_slack_complex_changelog() {
        let md = r#"## 1.0.0

### Added
- New feature one ([#1](https://github.com/org/repo/pull/1))
- **Breaking**: API change ([#2](https://github.com/org/repo/pull/2))

### Fixed
- Bug fix with `code` reference

### Changed
- Updated dependency"#;

        let slack = markdown_to_slack(md);

        // Version header should be skipped
        assert!(!slack.contains("## 1.0.0"));
        assert!(!slack.contains("1.0.0"));

        // Section headers converted to bold
        assert!(slack.contains("*Added*"));
        assert!(slack.contains("*Fixed*"));
        assert!(slack.contains("*Changed*"));

        // List items converted
        assert!(slack.contains("  • New feature one"));
        assert!(slack.contains("  • *Breaking*: API change"));
        assert!(slack.contains("  • Bug fix with `code` reference"));
        assert!(slack.contains("  • Updated dependency"));

        // Links converted
        assert!(slack.contains("<https://github.com/org/repo/pull/1|#1>"));
        assert!(slack.contains("<https://github.com/org/repo/pull/2|#2>"));
    }
}
