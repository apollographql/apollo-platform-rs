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

#[cfg(test)]
pub mod fake;

pub(crate) use cargo::CargoOps;
pub(crate) use context::{CiConfig, Context, PublishConfig};
pub(crate) use file::FileOps;
pub(crate) use git::GitOps;
pub(crate) use github::{GithubOps, PrInfo, PrSearchResult, PrState};
pub(crate) use metadata::{CrateMeta, InternalDep, MetadataOps};
pub(crate) use real::{
    RealCargoOps, RealFileOps, RealGitOps, RealGithubOps, RealMetadataOps, RealSemverOps,
};
pub(crate) use semver::{SemverCheckResult, SemverOps};

#[cfg(test)]
pub use fake::{
    FakeCargoOps, FakeCommit, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps,
    FakeSemverOps,
};
