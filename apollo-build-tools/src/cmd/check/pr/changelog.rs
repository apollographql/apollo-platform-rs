//! PR validation of the release sections of changed CHANGELOG.md files

use crate::cmd::info::find_version_section;
use crate::cmd::release::manifest::ReleaseManifest;
use crate::services::{Context, PrInfo};
use crate::support::{changelog_markdown, ci};
use miette::{Result, bail};
use std::collections::HashMap;
use std::path::Path;

/// Check the release's section of each CHANGELOG.md the PR changes for code blocks that are
/// never closed and Mermaid diagrams
///
/// The release's crates and versions come from the release manifest; without one there is no
/// release section to check.
pub(super) fn validate(ctx: &Context, pr_info: &PrInfo) -> Result<()> {
    println!("Validating changed changelogs...");

    let Some(manifest) = ReleaseManifest::read(ctx)? else {
        println!("  No release manifest found, skipping changelog validation");
        return Ok(());
    };
    let versions: HashMap<String, String> = manifest
        .releases
        .into_iter()
        .map(|release| (release.name, release.version))
        .collect();
    let crate_paths = ctx.metadata.crate_paths()?;

    let mut problems = Vec::new();
    for file in ctx.git.changed_files(&pr_info.base_ref())? {
        let path = Path::new(&file);
        if path.file_name().is_none_or(|name| name != "CHANGELOG.md") {
            continue;
        }
        let Some(version) = crate_paths
            .iter()
            .find(|(_, crate_path)| path.parent() == Some(crate_path.as_path()))
            .and_then(|(name, _)| versions.get(name))
        else {
            continue;
        };
        let absolute = ctx.workspace_root().join(path);
        if !ctx.fs.exists(&absolute) {
            continue;
        }
        let content = ctx.fs.read(&absolute)?;
        let Some((start_line, section)) = find_version_section(&content, version) else {
            continue;
        };
        problems.extend(
            changelog_markdown::check_code_blocks(&section)
                .into_iter()
                .map(|problem| format!("- `{file}`: {}", problem.offset_by(start_line - 1))),
        );
    }

    if problems.is_empty() {
        println!("  Changed changelogs are valid");
        return Ok(());
    }

    let details = problems.join("\n");
    let error_msg = format!("Changelog release sections would render incorrectly:\n\n{details}");
    ci::error(&ctx.ci, &error_msg);
    ci::write_failure_summary(
        &ctx.ci,
        &*ctx.fs,
        "Changelog Would Render Incorrectly",
        &format!(
            "The release's section of these changelogs would render incorrectly on GitHub and \
             in the release notes:\n\n{details}\n\n\
             Fix each line on this branch and push again."
        ),
        None,
    );
    bail!("{}", error_msg);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::{
        CrateMeta, FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps,
        FakeSemverOps,
    };
    use indoc::indoc;

    const MANIFEST: &str = r#"{"branch":"release/jolly-farmer","primary_crate":"my-crate","version":"0.2.0","releases":[{"name":"my-crate","version":"0.2.0"}]}"#;

    /// Validate a PR into the release branch that changes `my-crate/CHANGELOG.md` to `changelog`
    fn validate_changelog(changelog: &str) -> Result<()> {
        let git = FakeGitOps::new().with_changed_files(["my-crate/CHANGELOG.md"]);
        let fs = FakeFileOps::with_files([
            ("/test/workspace/.release.json", MANIFEST),
            ("/test/workspace/my-crate/CHANGELOG.md", changelog),
        ]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let ctx = Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            metadata,
            FakeSemverOps::new(),
        );
        let pr = PrInfo {
            number: 123,
            title: "release: jolly-farmer".to_string(),
            base_ref_name: "release/jolly-farmer".to_string(),
            ..Default::default()
        };
        validate(&ctx, &pr)
    }

    #[test]
    fn test_validate_rejects_unclosed_fence_in_release_section() {
        let result = validate_changelog(indoc! {"
            # Changelog

            ## [0.2.0]

            ### ✨ Features

            #### add retries

            ```rust
            let client = Client::new();

            ## [0.1.0]
        "});

        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("- `my-crate/CHANGELOG.md`: Line 9: the code block opened with"),
            "{err}"
        );
        assert!(err.contains("never closed"), "{err}");
    }

    #[test]
    fn test_validate_rejects_mermaid_in_release_section() {
        let result = validate_changelog(indoc! {"
            # Changelog

            ## [0.2.0]

            #### add retries

            ```mermaid
            flowchart LR
                A --> B
            ```
        "});

        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("- `my-crate/CHANGELOG.md`: Line 7: remove this Mermaid diagram"),
            "{err}"
        );
    }

    #[test]
    fn test_validate_ignores_earlier_releases() {
        let result = validate_changelog(indoc! {"
            # Changelog

            ## [0.2.0]

            #### add retries

            ## [0.1.0]

            ```mermaid
            flowchart LR
                A --> B
            ```
        "});

        assert!(result.is_ok(), "{result:?}");
    }
}
