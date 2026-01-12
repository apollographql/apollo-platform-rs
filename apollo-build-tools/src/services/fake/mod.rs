//! Fake implementations of service traits for testing
//!
//! These implementations use in-memory storage for deterministic tests.

mod cargo;
mod file;
mod git;
mod github;
mod metadata;
mod semver;

pub use cargo::FakeCargoOps;
pub use file::FakeFileOps;
pub use git::{FakeCommit, FakeGitOps};
pub use github::FakeGithubOps;
pub use metadata::FakeMetadataOps;
pub use semver::FakeSemverOps;
