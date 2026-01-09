//! Runtime context for dependency injection
//!
//! Commands accept Context to enable unit testing with mock implementations.

use super::{
    CargoOps, FileOps, GitOps, GithubOps, MetadataOps, RealCargoOps, RealFileOps, RealGitOps,
    RealGithubOps, RealMetadataOps, RealSemverOps, SemverOps,
};
#[cfg(test)]
use super::{FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps};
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
    pub fs: Box<dyn FileOps>,
    pub metadata: Box<dyn MetadataOps>,
    pub semver: Box<dyn SemverOps>,
    pub workspace_root: PathBuf,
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
        let git = Box::new(RealGitOps::new(workspace_root.clone()));
        Self {
            semver: Box::new(RealSemverOps::new(
                workspace_root.clone(),
                Box::new(RealGitOps::new(workspace_root.clone())),
            )),
            git,
            cargo: Box::new(RealCargoOps::new(workspace_root.clone())),
            github: Box::new(RealGithubOps::new(workspace_root.clone())),
            fs: Box::new(RealFileOps),
            metadata: Box::new(RealMetadataOps::new(workspace_root.clone())),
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
            semver: Box::new(RealSemverOps::new(
                workspace_root.clone(),
                Box::new(RealGitOps::new(workspace_root.clone())),
            )),
            git: Box::new(RealGitOps::new(workspace_root.clone())),
            cargo: Box::new(RealCargoOps::new(workspace_root.clone())),
            github: Box::new(RealGithubOps::new(workspace_root.clone())),
            fs: Box::new(RealFileOps),
            metadata: Box::new(RealMetadataOps::new(workspace_root.clone())),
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

/// Test utilities for Context
#[cfg(test)]
impl Context {
    /// Create a test context with fake implementations
    ///
    /// This provides a fully functional context for unit testing
    /// without any real I/O operations.
    pub fn test() -> Self {
        Self::test_with_all_fakes(
            FakeGitOps::new(),
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            FakeFileOps::new(),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
    }

    /// Create a test context with specific fake implementations (legacy)
    ///
    /// Use this when you need to configure the fakes with specific
    /// responses or state. For new tests, prefer test_with_all_fakes.
    pub fn test_with_fakes(
        git: FakeGitOps,
        cargo: FakeCargoOps,
        github: FakeGithubOps,
        fs: FakeFileOps,
    ) -> Self {
        Self::test_with_all_fakes(
            git,
            cargo,
            github,
            fs,
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
    }

    /// Create a test context with all fake implementations
    ///
    /// Use this when you need full control over all fakes.
    pub fn test_with_all_fakes(
        git: FakeGitOps,
        cargo: FakeCargoOps,
        github: FakeGithubOps,
        fs: FakeFileOps,
        metadata: FakeMetadataOps,
        semver: FakeSemverOps,
    ) -> Self {
        Self {
            git: Box::new(git),
            cargo: Box::new(cargo),
            github: Box::new(github),
            fs: Box::new(fs),
            metadata: Box::new(metadata),
            semver: Box::new(semver),
            workspace_root: PathBuf::from("/test/workspace"),
            ci: CiConfig::default(),
            publish: PublishConfig::default(),
            github_repo: None,
        }
    }

    /// Create a test context with custom workspace root
    pub fn test_with_root(workspace_root: PathBuf) -> Self {
        Self {
            git: Box::new(FakeGitOps::new()),
            cargo: Box::new(FakeCargoOps::new()),
            github: Box::new(FakeGithubOps::new()),
            fs: Box::new(FakeFileOps::new()),
            metadata: Box::new(FakeMetadataOps::new()),
            semver: Box::new(FakeSemverOps::new()),
            workspace_root,
            ci: CiConfig::default(),
            publish: PublishConfig::default(),
            github_repo: None,
        }
    }
}
