//! Fake metadata operations for testing

use crate::services::{CrateMeta, InternalDep, MetadataOps};
use miette::Result;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Default)]
struct FakeMetadataState {
    crates: Vec<CrateMeta>,
}

/// In-memory metadata operations for testing
///
/// Clone before passing to `Context` to retain a handle for assertions.
#[derive(Clone, Default)]
pub struct FakeMetadataOps {
    state: Rc<RefCell<FakeMetadataState>>,
}

impl FakeMetadataOps {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a crate to the fake workspace.
    pub fn with_crate(self, meta: CrateMeta) -> Self {
        self.state.borrow_mut().crates.push(meta);
        self
    }

    /// Return all registered crates (useful for deriving test tags).
    pub fn crates(&self) -> Vec<CrateMeta> {
        self.state.borrow().crates.clone()
    }
}

impl MetadataOps for FakeMetadataOps {
    fn crate_paths(&self) -> Result<Vec<(String, PathBuf)>> {
        let state = self.state.borrow();
        let mut paths: Vec<_> = state
            .crates
            .iter()
            .map(|c| (c.name.clone(), c.path.clone()))
            .collect();
        paths.sort_by_key(|(_, path)| Reverse(path.as_os_str().len()));
        Ok(paths)
    }

    fn proc_macro_crates(&self) -> Result<HashSet<String>> {
        Ok(self
            .state
            .borrow()
            .crates
            .iter()
            .filter(|c| c.is_proc_macro)
            .map(|c| c.name.clone())
            .collect())
    }

    fn all_crates(&self) -> Result<Vec<CrateMeta>> {
        Ok(self.state.borrow().crates.clone())
    }

    fn repository_url(&self) -> Result<Option<String>> {
        Ok(None)
    }
}

/// Helper constructors for building `CrateMeta` in tests.
impl CrateMeta {
    /// Create a library crate.
    pub fn library(name: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self {
            name: name.into(),
            version: "0.1.0".to_string(),
            path: path.into(),
            is_proc_macro: false,
            is_binary: false,
            is_publishable: true,
            internal_deps: Vec::new(),
            self_dependency_tables: Vec::new(),
        }
    }

    /// Create a proc-macro crate.
    pub fn proc_macro(name: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self {
            name: name.into(),
            version: "0.1.0".to_string(),
            path: path.into(),
            is_proc_macro: true,
            is_binary: false,
            is_publishable: true,
            internal_deps: Vec::new(),
            self_dependency_tables: Vec::new(),
        }
    }

    /// Set the version.
    pub fn with_version(mut self, version: impl Into<String>) -> Self {
        self.version = version.into();
        self
    }

    /// Add an internal dependency.
    pub fn with_dep(mut self, name: impl Into<String>) -> Self {
        self.internal_deps.push(InternalDep {
            name: name.into(),
            source: None,
        });
        self
    }

    /// List this crate as its own dependency in `table`.
    pub fn with_self_dependency(mut self, table: impl Into<String>) -> Self {
        self.self_dependency_tables.push(table.into());
        self
    }
}
