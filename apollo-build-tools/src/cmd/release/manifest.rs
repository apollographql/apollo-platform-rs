//! Release manifest persisted to `.release.json` on the release branch
//!
//! Written to the release branch by `release ci prep` on the initial run, so
//! all RC-phase commands have an authoritative crate list immediately.
//! Removed by `ci merge-back` before the merge-back PR is opened so main
//! never sees the file. Release tags keep it, so planning can read what the
//! last release shipped from the tag's tree.

use crate::release_plan::ReleasePlan;
use crate::services::{Context, GitOps};
use miette::{Result, miette};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub(crate) const MANIFEST_FILENAME: &str = ".release.json";

/// Metadata describing what a release branch is publishing.
///
/// Written to `.release.json` at the workspace root when the release branch is
/// created. All subsequent commands (`ci rc-build`, `ci rc-tag`, `ci tag`,
/// `ci crates-publish`, `ci github-release`) read this file instead of re-deriving
/// the crate list from git history or PR metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ReleaseManifest {
    /// The release branch name (e.g. `release/jolly-farmer`).
    #[serde(default)]
    pub branch: String,
    /// The primary crate driving the release.
    pub primary_crate: String,
    /// The final release version (no `-rc` suffix).
    pub version: String,
    /// All crates included in the release, in publish order.
    pub releases: Vec<ManifestEntry>,
    /// Changeset files rolled into the release's changelogs, relative to the
    /// workspace root. `ci merge-back` removes any that main still carries.
    #[serde(default)]
    pub consumed_changesets: Vec<String>,
    /// Main commits whose change the release branch also carries. Planning
    /// skips them after the release ships.
    #[serde(default)]
    pub picks: Vec<Pick>,
}

/// A main commit brought onto the release branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Pick {
    pub source_sha: String,
    #[serde(default)]
    pub source_pr: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ManifestEntry {
    pub name: String,
    pub version: String,
}

impl ReleaseManifest {
    /// Build a manifest from a release plan.
    pub(crate) fn from_plan(
        branch: &str,
        primary_crate: &str,
        version: &str,
        plan: &ReleasePlan,
    ) -> Self {
        Self {
            branch: branch.to_string(),
            primary_crate: primary_crate.to_string(),
            version: version.to_string(),
            releases: plan
                .releases
                .iter()
                .map(|r| ManifestEntry {
                    name: r.name.clone(),
                    version: r.new_version.to_string(),
                })
                .collect(),
            consumed_changesets: Vec::new(),
            picks: Vec::new(),
        }
    }

    /// Read `.release.json` as committed at `rev`, returning `None` if absent.
    pub(crate) fn read_at(git: &dyn GitOps, rev: &str) -> Result<Option<Self>> {
        git.show_file_if_exists(rev, MANIFEST_FILENAME)?
            .map(|content| Self::parse(&content))
            .transpose()
    }

    /// Main commits the release at `rev` picked. Empty when `rev` has no manifest.
    pub(crate) fn picked_at(git: &dyn GitOps, rev: &str) -> Result<HashSet<String>> {
        Ok(Self::read_at(git, rev)?
            .map(|manifest| manifest.picks.into_iter().map(|p| p.source_sha).collect())
            .unwrap_or_default())
    }

    /// Record consumed changesets, keeping the list sorted and free of duplicates.
    pub(crate) fn record_consumed(&mut self, paths: impl IntoIterator<Item = String>) {
        self.consumed_changesets.extend(paths);
        self.consumed_changesets.sort();
        self.consumed_changesets.dedup();
    }

    /// Record picks not already present.
    pub(crate) fn record_picks(&mut self, picks: impl IntoIterator<Item = Pick>) {
        for pick in picks {
            if !self.picks.iter().any(|p| p.source_sha == pick.source_sha) {
                self.picks.push(pick);
            }
        }
    }

    fn parse(content: &str) -> Result<Self> {
        serde_json::from_str(content)
            .map_err(|e| miette!("Failed to parse {MANIFEST_FILENAME}: {e}"))
    }

    /// Read `.release.json` from the workspace root, returning `None` if absent.
    pub(crate) fn read(ctx: &Context) -> Result<Option<Self>> {
        let path = manifest_path(ctx);
        if !ctx.fs.exists(&path) {
            return Ok(None);
        }
        Self::parse(&ctx.fs.read(&path)?).map(Some)
    }

    /// Write `.release.json` to the workspace root.
    pub(crate) fn write(&self, ctx: &Context) -> Result<()> {
        let content = serde_json::to_string_pretty(self)
            .map_err(|e| miette!("Failed to serialize manifest: {e}"))?;
        ctx.fs.write(&manifest_path(ctx), &content)
    }

    /// Delete `.release.json` from the workspace root. No-op if already absent.
    pub(crate) fn delete(ctx: &Context) -> Result<()> {
        let path = manifest_path(ctx);
        if ctx.fs.exists(&path) {
            ctx.fs.remove_file(&path)?;
        }
        Ok(())
    }
}

fn manifest_path(ctx: &Context) -> std::path::PathBuf {
    ctx.workspace_root().join(MANIFEST_FILENAME)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::fake::FakeGitOps;

    #[test]
    fn manifest_without_consumed_changesets_or_picks_parses() {
        let manifest = ReleaseManifest::parse(
            r#"{"branch":"release/quiet-lagoon","primary_crate":"core","version":"0.2.0","releases":[{"name":"core","version":"0.2.0"}]}"#,
        )
        .unwrap();

        assert!(manifest.consumed_changesets.is_empty());
        assert!(manifest.picks.is_empty());
    }

    #[test]
    fn picked_at_reads_the_manifest_committed_at_the_tag() {
        let git = FakeGitOps::new().with_file_content(
            "core@0.2.0",
            MANIFEST_FILENAME,
            r#"{"primary_crate":"core","version":"0.2.0","releases":[],"picks":[{"source_sha":"abc123","source_pr":12}]}"#,
        );

        let picked = ReleaseManifest::picked_at(&git, "core@0.2.0").unwrap();

        assert_eq!(picked, HashSet::from(["abc123".to_string()]));
        assert!(
            ReleaseManifest::picked_at(&git, "core@0.1.0")
                .unwrap()
                .is_empty()
        );
    }
}
