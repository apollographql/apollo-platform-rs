//! Release planning for the pinned dependency model
//!
//! This module implements the release planning algorithm that determines:
//! - Which crates need to be released together
//! - What versions they should be bumped to
//! - Which crates need their dependencies re-pinned

mod plan;
mod types;

pub(crate) use plan::{
    create_release_plan, create_release_plan_from_git, create_release_plan_with_additions,
    expand_plan_for_version_override,
};
pub(crate) use types::{CrateRelease, ReleasePlan, ReleaseReason};
