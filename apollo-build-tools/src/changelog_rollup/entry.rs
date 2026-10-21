//! Changelog entry types

use crate::support::changeset::Changeset;
use crate::support::commit_types::ChangeType;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Metadata about a PR or commit that introduced a changelog entry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct PrMetadata {
    /// PR number (None if commit couldn't be linked to a PR)
    pub number: Option<u32>,
    /// PR title (or commit subject if no PR)
    pub title: String,
    /// Authors who contributed to the PR/commit
    pub authors: Vec<String>,
    /// The merge commit or cherry-pick commit
    pub commit_hash: String,
    /// Whether this was a cherry-pick
    pub is_cherry_pick: bool,
    /// Original PR number if this was cherry-picked from another PR
    pub cherry_picked_from: Option<u32>,
}

/// A single changelog entry parsed from a markdown file
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ChangelogEntry {
    /// Path to the original markdown file
    pub file_path: PathBuf,
    /// The short description from frontmatter
    pub description: String,
    /// The body content after frontmatter (may be empty)
    pub body: String,
    /// Whether this is a breaking change
    pub breaking: bool,
    /// The change type (feat, fix, etc.)
    pub change_type: ChangeType,
    /// PR metadata (None for uncommitted files)
    pub pr: Option<PrMetadata>,
    /// When the file was added
    pub added_at: DateTime<Utc>,
    /// Related PR numbers from frontmatter
    #[serde(default)]
    pub related_prs: Vec<u32>,
}

impl ChangelogEntry {
    /// The entry for a parsed changeset read from `file_path`
    pub(crate) fn new(
        file_path: PathBuf,
        changeset: Changeset,
        pr: Option<PrMetadata>,
        added_at: DateTime<Utc>,
    ) -> Self {
        Self {
            file_path,
            change_type: ChangeType::from_commit(&changeset.base_type, changeset.breaking),
            description: changeset.frontmatter.description,
            body: changeset.body,
            breaking: changeset.breaking,
            pr,
            added_at,
            related_prs: changeset.frontmatter.related_prs,
        }
    }
}
