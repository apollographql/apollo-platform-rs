//! Service traits for I/O abstraction
//!
//! These traits define the I/O boundaries of the build tools,
//! enabling dependency injection for testing.

mod cargo;
mod context;
mod file;
mod git;
mod github;
mod metadata;
mod real;
mod semver;

// Fake implementations are used for both testing and dry-run/preview scenarios
pub(crate) mod fake;

pub(crate) use cargo::CargoOps;
pub(crate) use context::{CiConfig, Context, PublishConfig};
pub(crate) use file::FileOps;
pub(crate) use git::GitOps;
pub(crate) use github::{
    ApiResponse, GithubOps, PrInfo, PrSearchResult, PrState, ReleaseCreation, WriteMethod,
};
pub(crate) use metadata::{CrateMeta, InternalDep, MetadataOps};
pub(crate) use real::{
    RealCargoOps, RealFileOps, RealGitOps, RealGithubOps, RealMetadataOps, RealSemverOps,
};
pub(crate) use semver::{SemverCheckResult, SemverOps};

// FakeFileOps is used for dry-run/preview scenarios, not just tests
pub(crate) use fake::FakeFileOps;

#[cfg(test)]
pub(crate) use github::PrAuthor;

#[cfg(test)]
pub use fake::{
    FakeCargoOps, FakeCommit, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps, SemverCall,
};
