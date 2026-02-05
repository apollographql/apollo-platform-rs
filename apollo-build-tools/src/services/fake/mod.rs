//! Fake implementations of service traits for testing and preview
//!
//! These implementations use in-memory storage for deterministic tests
//! and dry-run/preview scenarios.

// Allow dead_code and unused_imports in non-test builds since most fakes are
// only used in tests, but FakeFileOps is also used for dry-run/preview scenarios.
#![allow(dead_code, unused_imports)]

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
pub use semver::{FakeSemverOps, SemverCall, SemverCallRecorder};
