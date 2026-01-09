//! Fake metadata operations for testing

use crate::core::services::{CrateMeta, MetadataOps};
use miette::Result;
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;

/// In-memory metadata operations for testing
#[derive(Default)]
pub struct FakeMetadataOps {
    workspace_root: RefCell<PathBuf>,
    crates: RefCell<Vec<CrateMeta>>,
    repository_url: RefCell<Option<String>>,
}

impl FakeMetadataOps {
    pub fn new() -> Self {
        Self {
            workspace_root: RefCell::new(PathBuf::from("/test/workspace")),
            ..Default::default()
        }
    }

    /// Set the workspace root
    pub fn with_workspace_root(self, root: impl Into<PathBuf>) -> Self {
        *self.workspace_root.borrow_mut() = root.into();
        self
    }

    /// Add a crate to the fake workspace
    pub fn with_crate(self, meta: CrateMeta) -> Self {
        self.crates.borrow_mut().push(meta);
        self
    }

    /// Add multiple crates to the fake workspace
    pub fn with_crates(self, crates: impl IntoIterator<Item = CrateMeta>) -> Self {
        self.crates.borrow_mut().extend(crates);
        self
    }

    /// Set the repository URL
    pub fn with_repository_url(self, url: impl Into<String>) -> Self {
        *self.repository_url.borrow_mut() = Some(url.into());
        self
    }
}

impl MetadataOps for FakeMetadataOps {
    fn workspace_root(&self) -> Result<PathBuf> {
        Ok(self.workspace_root.borrow().clone())
    }

    fn crate_paths(&self) -> Result<Vec<(String, PathBuf)>> {
        let crates = self.crates.borrow();
        let mut paths: Vec<_> = crates
            .iter()
            .map(|c| (c.name.clone(), c.path.clone()))
            .collect();

        // Sort by path length descending for most-specific-first matching
        paths.sort_by(|a, b| b.1.as_os_str().len().cmp(&a.1.as_os_str().len()));
        Ok(paths)
    }

    fn proc_macro_crates(&self) -> Result<HashSet<String>> {
        let crates = self.crates.borrow();
        Ok(crates
            .iter()
            .filter(|c| c.is_proc_macro)
            .map(|c| c.name.clone())
            .collect())
    }

    fn all_crates(&self) -> Result<Vec<CrateMeta>> {
        Ok(self.crates.borrow().clone())
    }

    fn repository_url(&self) -> Result<Option<String>> {
        Ok(self.repository_url.borrow().clone())
    }
}

/// Helper to create a simple CrateMeta for testing
impl CrateMeta {
    /// Create a library crate for testing
    pub fn library(name: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self {
            name: name.into(),
            version: "0.1.0".to_string(),
            path: path.into(),
            is_proc_macro: false,
            is_binary: false,
            internal_deps: Vec::new(),
        }
    }

    /// Create a proc macro crate for testing
    pub fn proc_macro(name: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self {
            name: name.into(),
            version: "0.1.0".to_string(),
            path: path.into(),
            is_proc_macro: true,
            is_binary: false,
            internal_deps: Vec::new(),
        }
    }

    /// Create a binary crate for testing
    pub fn binary(name: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self {
            name: name.into(),
            version: "0.1.0".to_string(),
            path: path.into(),
            is_proc_macro: false,
            is_binary: true,
            internal_deps: Vec::new(),
        }
    }

    /// Set the version
    pub fn with_version(mut self, version: impl Into<String>) -> Self {
        self.version = version.into();
        self
    }

    /// Add an internal dependency
    pub fn with_dep(mut self, name: impl Into<String>) -> Self {
        self.internal_deps.push(crate::core::services::InternalDep {
            name: name.into(),
            is_dev: false,
            source: None,
        });
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crate_paths() {
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("foo", "foo"))
            .with_crate(CrateMeta::library("bar", "crates/bar"));

        let paths = metadata.crate_paths().unwrap();
        assert_eq!(paths.len(), 2);

        // Should be sorted by path length descending
        assert_eq!(paths[0].0, "bar");
        assert_eq!(paths[1].0, "foo");
    }

    #[test]
    fn test_proc_macro_crates() {
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("foo", "foo"))
            .with_crate(CrateMeta::proc_macro("foo-derive", "foo-derive"));

        let proc_macros = metadata.proc_macro_crates().unwrap();
        assert_eq!(proc_macros.len(), 1);
        assert!(proc_macros.contains("foo-derive"));
    }

    #[test]
    fn test_all_crates() {
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("foo", "foo").with_version("1.0.0"))
            .with_crate(CrateMeta::binary("cli", "cli"));

        let crates = metadata.all_crates().unwrap();
        assert_eq!(crates.len(), 2);
        assert_eq!(crates[0].version, "1.0.0");
        assert!(crates[1].is_binary);
    }
}
