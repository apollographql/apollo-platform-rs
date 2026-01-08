//! Runtime context for dependency injection
//!
//! Commands accept Context to enable unit testing with mock implementations.

use super::{
    CargoOps, FileOps, GitOps, GithubOps, RealCargoOps, RealFileOps, RealGitOps, RealGithubOps,
};
use crate::PublishStrategy;
use std::path::PathBuf;

/// CI-specific configuration
#[derive(Debug, Clone, Default)]
pub struct CiConfig {
    /// Whether CI mode is enabled
    pub enabled: bool,
    /// Path to write job summaries
    pub summary_file: Option<PathBuf>,
}

/// Publishing configuration
#[derive(Debug, Clone, Default)]
pub struct PublishConfig {
    /// Publishing strategy for dependencies
    pub strategy: Option<PublishStrategy>,
    /// Git repository URL (for git strategy)
    pub repo_url: Option<String>,
    /// Registry name (for registry strategy)
    pub registry_name: Option<String>,
}

/// Runtime context containing all service implementations
///
/// This struct provides dependency injection for all I/O operations,
/// enabling testing with mock implementations.
pub struct Context {
    pub git: Box<dyn GitOps>,
    pub cargo: Box<dyn CargoOps>,
    pub github: Box<dyn GithubOps>,
    /// File operations (infrastructure for testing, not yet wired up)
    #[allow(dead_code)]
    pub fs: Box<dyn FileOps>,
    pub workspace_root: PathBuf,
    /// CI configuration (infrastructure for testing, not yet wired up)
    #[allow(dead_code)]
    pub ci: CiConfig,
    /// Publishing configuration
    pub publish: PublishConfig,
    /// GitHub repository (owner/repo) for changelog links
    pub github_repo: Option<String>,
}

impl Context {
    /// Create context with real implementations for production use
    #[allow(dead_code)]
    pub fn real(workspace_root: PathBuf) -> Self {
        Self {
            git: Box::new(RealGitOps::new(workspace_root.clone())),
            cargo: Box::new(RealCargoOps::new(workspace_root.clone())),
            github: Box::new(RealGithubOps::new(workspace_root.clone())),
            fs: Box::new(RealFileOps),
            workspace_root,
            ci: CiConfig::default(),
            publish: PublishConfig::default(),
            github_repo: None,
        }
    }

    /// Create context with configuration from CLI arguments
    pub fn with_config(
        workspace_root: PathBuf,
        ci: CiConfig,
        publish: PublishConfig,
        github_repo: Option<String>,
    ) -> Self {
        Self {
            git: Box::new(RealGitOps::new(workspace_root.clone())),
            cargo: Box::new(RealCargoOps::new(workspace_root.clone())),
            github: Box::new(RealGithubOps::new(workspace_root.clone())),
            fs: Box::new(RealFileOps),
            workspace_root,
            ci,
            publish,
            github_repo,
        }
    }

    /// Get workspace root path
    pub fn workspace_root(&self) -> &PathBuf {
        &self.workspace_root
    }

    /// Check if CI mode is enabled
    #[allow(dead_code)]
    pub fn is_ci(&self) -> bool {
        self.ci.enabled
    }
}
