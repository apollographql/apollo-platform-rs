//! Real implementations of service traits
//!
//! These implementations use actual subprocess calls and file I/O.

mod cargo;
mod file;
mod git;
mod github;

pub use cargo::RealCargoOps;
pub use file::RealFileOps;
pub use git::RealGitOps;
pub use github::RealGithubOps;
