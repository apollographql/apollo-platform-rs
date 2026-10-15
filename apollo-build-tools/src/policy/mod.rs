//! Repository rules as code: `[policy]` in `.build-tools/config.toml` and the live comparison

mod api;
mod apply;
mod check;
mod file;
mod pattern;
mod report;
mod ruleset;

pub(crate) use api::Api;
pub(crate) use apply::Plan;
pub(crate) use check::check;
pub(crate) use file::RepositoryFile;
pub(crate) use report::{Outcome, Report};

#[cfg(test)]
mod tests;
