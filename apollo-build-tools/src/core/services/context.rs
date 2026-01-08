//! Runtime context for dependency injection
//!
//! This module is infrastructure for future test double support.
//! Commands can be migrated to accept Context instead of workspace_root
//! to enable unit testing without subprocess calls.

use super::{EnvOps, FileOps, GitOps, RealEnvOps, RealFileOps, RealGitOps};
use std::path::PathBuf;

/// Runtime context containing all service implementations
///
/// This struct provides dependency injection for all I/O operations,
/// enabling testing with mock implementations.
#[allow(dead_code)]
pub struct Context {
    pub git: Box<dyn GitOps>,
    pub fs: Box<dyn FileOps>,
    pub env: Box<dyn EnvOps>,
    pub workspace_root: PathBuf,
}

#[allow(dead_code)]
impl Context {
    /// Create context with real implementations for production use
    pub fn real(workspace_root: PathBuf) -> Self {
        Self {
            git: Box::new(RealGitOps::new(workspace_root.clone())),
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
