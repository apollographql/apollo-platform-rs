//! Service traits for I/O abstraction
//!
//! These traits define the I/O boundaries of the build tools,
//! enabling dependency injection for testing.

mod cargo;
mod context;
mod git;
mod github;
mod real;

pub use cargo::CargoOps;
pub use git::GitOps;
pub use github::GithubOps;
pub use real::{RealCargoOps, RealGithubOps, RealGitOps};

// Infrastructure for future test doubles - not yet wired up
#[allow(unused_imports)]
pub use context::Context;
#[allow(unused_imports)]
pub use real::{RealEnvOps, RealFileOps};

use miette::Result;
use std::path::Path;

/// File system operations (for future test double support)
#[allow(dead_code)]
pub trait FileOps {
    /// Read file contents as string
    fn read(&self, path: &Path) -> Result<String>;

    /// Write string contents to file
    fn write(&self, path: &Path, content: &str) -> Result<()>;

    /// Check if path exists
    fn exists(&self, path: &Path) -> bool;

    /// Create directory and all parent directories
    fn create_dir_all(&self, path: &Path) -> Result<()>;
}

/// Environment variable access (for future test double support)
#[allow(dead_code)]
pub trait EnvOps {
    /// Get environment variable value
    fn var(&self, name: &str) -> Option<String>;
}
