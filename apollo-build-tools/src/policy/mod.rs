//! Repository rules as code: `[policy]` in `.build-tools/config.toml` and the live comparison

mod api;
mod apply;
mod check;
mod file;
pub(crate) mod pattern;
mod preflight;
mod report;
mod request;
mod ruleset;

pub(crate) use api::{Api, PULL_REQUESTS_READ, Read, repo};
pub(crate) use apply::Plan;
pub(crate) use check::{check, compare};
pub(crate) use file::{Actor, BypassActor, Policy, RELEASE_APP, RepositoryFile};
pub(crate) use preflight::{PolicyDrift, release_preflight};
pub(crate) use report::{Outcome, Report};

#[cfg(test)]
mod tests;
