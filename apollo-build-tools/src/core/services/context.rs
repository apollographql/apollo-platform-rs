//! Runtime context for dependency injection
//!
//! Commands accept Context to enable unit testing with mock implementations.

use super::{
    CargoOps, EnvOps, FileOps, GithubOps, GitOps, RealCargoOps, RealEnvOps, RealFileOps,
    RealGithubOps, RealGitOps,
};
use std::path::PathBuf;

/// Runtime context containing all service implementations
///
/// This struct provides dependency injection for all I/O operations,
/// enabling testing with mock implementations.
///
/// Currently commands use `workspace_root()` and call helper modules (git, cargo, github)
/// that create real implementations internally. The service fields are infrastructure
/// for future migration to direct Context usage in tests.
pub struct Context {
    #[allow(dead_code)]
    pub git: Box<dyn GitOps>,
    #[allow(dead_code)]
    pub cargo: Box<dyn CargoOps>,
    #[allow(dead_code)]
    pub github: Box<dyn GithubOps>,
    #[allow(dead_code)]
    pub fs: Box<dyn FileOps>,
    #[allow(dead_code)]
    pub env: Box<dyn EnvOps>,
    pub workspace_root: PathBuf,
}

impl Context {
    /// Create context with real implementations for production use
    pub fn real(workspace_root: PathBuf) -> Self {
        Self {
            git: Box::new(RealGitOps::new(workspace_root.clone())),
            cargo: Box::new(RealCargoOps::new(workspace_root.clone())),
            github: Box::new(RealGithubOps::new(workspace_root.clone())),
            fs: Box::new(RealFileOps),
            env: Box::new(RealEnvOps),
            workspace_root,
        }
    }

    /// Get workspace root path
    pub fn workspace_root(&self) -> &PathBuf {
        &self.workspace_root
    }
}
