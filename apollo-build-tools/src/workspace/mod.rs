//! Workspace model for release planning
//!
//! This module provides a representation of the workspace state that can be used for:
//! - Unit testing release planning logic
//! - Dry-run previews of releases
//! - Validation of workspace state
//!
//! The key concept is **dependency state**: internal workspace dependencies can be either
//! **pinned** (using a git+tag reference) or **unpinned** (using a local path).

mod dependency;
mod loader;
mod model;

pub(crate) use dependency::{DependencyState, ExternalGitDep};
pub(crate) use model::{Commit, CrateInfo, Workspace};

#[cfg(test)]
pub mod fixtures;
