//! Real implementations of service traits
//!
//! These implementations use actual subprocess calls and file I/O.

mod cargo;
mod file;
mod git;
mod github;
mod metadata;
mod semver;

pub(crate) use cargo::RealCargoOps;
pub(crate) use file::RealFileOps;
pub(crate) use git::RealGitOps;
pub(crate) use github::RealGithubOps;
pub(crate) use metadata::RealMetadataOps;
pub(crate) use semver::RealSemverOps;
