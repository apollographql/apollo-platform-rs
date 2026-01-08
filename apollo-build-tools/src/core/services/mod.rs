//! Service traits for I/O abstraction
//!
//! These traits define the I/O boundaries of the build tools,
//! enabling dependency injection for testing.

mod cargo;
mod context;
mod git;
mod github;
mod real;

#[cfg(test)]
pub mod fake;

pub use cargo::CargoOps;
pub use context::{CiConfig, Context, PublishConfig};
pub use git::GitOps;
pub use github::GithubOps;
pub use real::{RealCargoOps, RealFileOps, RealGitOps, RealGithubOps};

#[cfg(test)]
pub use fake::FakeFileOps;

use miette::Result;
use std::path::{Path, PathBuf};

/// File system operations
///
/// Infrastructure for testability - commands can use via Context.
#[allow(dead_code)]
pub trait FileOps {
    /// Read file contents as string
    fn read(&self, path: &Path) -> Result<String>;

    /// Write string contents to file
    fn write(&self, path: &Path, content: &str) -> Result<()>;

    /// Append string contents to file (creates if doesn't exist)
    fn append(&self, path: &Path, content: &str) -> Result<()>;

    /// Check if path exists
    fn exists(&self, path: &Path) -> bool;

    /// Create directory and all parent directories
    fn create_dir_all(&self, path: &Path) -> Result<()>;

    /// Read directory contents, returning paths of entries
    fn read_dir(&self, path: &Path) -> Result<Vec<PathBuf>>;

    /// Remove a file
    fn remove_file(&self, path: &Path) -> Result<()>;
}
