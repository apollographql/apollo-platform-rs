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

pub use cargo::CargoOps;
pub use context::{CiConfig, Context, PublishConfig};
pub use file::FileOps;
pub use git::GitOps;
pub use github::{GithubOps, PrInfo, PrSearchResult, PrState};
pub use metadata::{CrateMeta, InternalDep, MetadataOps};
pub use real::{
    RealCargoOps, RealFileOps, RealGitOps, RealGithubOps, RealMetadataOps, RealSemverOps,
};
pub use semver::{SemverCheckResult, SemverOps};

#[cfg(test)]
pub use fake::{
    FakeCargoOps, FakeCommit, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps,
    FakeSemverOps,
};
