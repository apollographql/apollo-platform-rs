//! Release manifest persisted to `.release.json` on the release branch
//!
//! Written to the release branch by `release update` on the initial run, so
//! all RC-phase commands have an authoritative crate list immediately.
//! Removed by `reconcile` before the reconciliation PR is opened so main
//! never sees the file.

use crate::release_plan::ReleasePlan;
use crate::services::Context;
use miette::{Result, miette};
use serde::{Deserialize, Serialize};

pub(crate) const MANIFEST_FILENAME: &str = ".release.json";

/// Metadata describing what a release branch is publishing.
///
/// Written to `.release.json` at the workspace root when the release branch is
/// created. All subsequent commands (`rc-create`, `rc-tag`, `tag`,
/// `cargo-publish`, `github-release`) read this file instead of re-deriving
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
        }
    }

    /// Read `.release.json` from the workspace root, returning `None` if absent.
    pub(crate) fn read(ctx: &Context) -> Result<Option<Self>> {
        let path = manifest_path(ctx);
        if !ctx.fs.exists(&path) {
            return Ok(None);
        }
        let content = ctx.fs.read(&path)?;
        let manifest: Self = serde_json::from_str(&content)
            .map_err(|e| miette!("Failed to parse {MANIFEST_FILENAME}: {e}"))?;
        Ok(Some(manifest))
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
