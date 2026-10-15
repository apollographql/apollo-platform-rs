//! Extract releases for a release branch (CI only)

use super::github_output::write_github_output;
use crate::cmd::release::manifest::ReleaseManifest;
use crate::services::Context;
use clap::Args;
use miette::{Result, bail};

/// Read releases from the final PR body and write them to GITHUB_OUTPUT (CI only)
#[derive(Args)]
pub(crate) struct BranchReleasesCmd {
    /// Release branch name (e.g., release/apollo-errors@0.1.0)
    pub(crate) branch: String,
}

impl BranchReleasesCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        // Prefer the manifest written to the release branch by `release update`.
        if let Some(manifest) = ReleaseManifest::read(ctx)? {
            let releases: Vec<String> = manifest
                .releases
                .iter()
                .map(|e| format!("{}@{}", e.name, e.version))
                .collect();
            let releases_str = releases.join(",");
            eprintln!("Found releases from manifest: {releases_str}");
            write_github_output(&ctx.ci, &*ctx.fs, "releases", &releases_str)?;
            write_github_output(&ctx.ci, &*ctx.fs, "branch", &manifest.branch)?;
            return Ok(());
        }

        // Fall back to extracting releases from the final PR body for branches
        // created before manifests were introduced.
        let final_branch = format!("{}-final", self.branch);

        let Some(pr_number) = ctx.github.pr_list(&self.branch, &final_branch)? else {
            eprintln!(
                "No PR found for {} → {}, skipping",
                final_branch, self.branch
            );
            write_github_output(&ctx.ci, &*ctx.fs, "skip", "true")?;
            return Ok(());
        };

        let pr = ctx.github.pr_view(Some(pr_number))?;
        let releases = parse_releases(&pr.body)?;
        eprintln!("Found releases from PR #{pr_number}: {releases}");
        write_github_output(&ctx.ci, &*ctx.fs, "releases", &releases)?;

        Ok(())
    }
}

fn parse_releases(body: &str) -> Result<String> {
    const START: &str = "<!-- RELEASES_START -->";
    const END: &str = "<!-- RELEASES_END -->";

    let start_pos = body
        .find(START)
        .ok_or_else(|| miette::miette!("RELEASES_START marker not found in PR body"))?
        + START.len();
    let end_pos = body[start_pos..]
        .find(END)
        .ok_or_else(|| miette::miette!("RELEASES_END marker not found in PR body"))?
        + start_pos;

    let releases: Vec<String> = body[start_pos..end_pos]
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let start = line.find('`')? + 1;
            let end = line[start..].find('`')? + start;
            let entry = &line[start..end];
            entry.contains('@').then(|| entry.to_string())
        })
        .collect();

    if releases.is_empty() {
        bail!("No releases found in PR body between RELEASES markers");
    }

    Ok(releases.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::PrInfo;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };

    fn test_context(github: FakeGithubOps) -> Context {
        Context::test_with_all_fakes(
            FakeGitOps::new(),
            FakeCargoOps::new(),
            github,
            FakeFileOps::new(),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
    }

    fn pr_with_body(body: &str) -> PrInfo {
        PrInfo {
            number: 42,
            title: "Final release".to_string(),
            base_ref_name: "release/my-crate@1.0.0".to_string(),
            body: body.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn test_no_pr_succeeds() {
        let ctx = test_context(FakeGithubOps::new());
        let cmd = BranchReleasesCmd {
            branch: "release/my-crate@1.0.0".to_string(),
        };
        assert!(cmd.run(&ctx).is_ok());
    }

    #[test]
    fn test_single_release() {
        let body = "## Releases\n\n<!-- RELEASES_START -->\n- `my-crate@1.0.0` (0.9.0 → 1.0.0, minor)\n<!-- RELEASES_END -->\n";
        let github = FakeGithubOps::new()
            .with_pr_list_result(42)
            .with_pr_info(pr_with_body(body));
        let ctx = test_context(github);
        let cmd = BranchReleasesCmd {
            branch: "release/my-crate@1.0.0".to_string(),
        };
        assert!(cmd.run(&ctx).is_ok());
    }

    #[test]
    fn test_multiple_releases() {
        let body = "<!-- RELEASES_START -->\n- `apollo-errors@0.2.0` (0.1.0 → 0.2.0, minor)\n- `apollo-redaction@0.1.1` (0.1.0 → 0.1.1, patch)\n<!-- RELEASES_END -->\n";
        assert_eq!(
            parse_releases(body).unwrap(),
            "apollo-errors@0.2.0,apollo-redaction@0.1.1"
        );
    }

    #[test]
    fn test_missing_start_marker_errors() {
        let body = "<!-- RELEASES_END -->";
        assert!(parse_releases(body).is_err());
    }

    #[test]
    fn test_missing_end_marker_errors() {
        let body = "<!-- RELEASES_START -->";
        assert!(parse_releases(body).is_err());
    }

    #[test]
    fn test_empty_section_errors() {
        let body = "<!-- RELEASES_START -->\n<!-- RELEASES_END -->";
        assert!(parse_releases(body).is_err());
    }
}
