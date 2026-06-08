//! Fake cargo operations for testing

use crate::services::CargoOps;
use miette::Result;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

/// In-memory cargo operations for testing
#[derive(Default)]
pub struct FakeCargoOps {
    /// Published crates (name, registry)
    published: RefCell<Vec<(String, String)>>,
    /// Crates published to crates.io (name only)
    published_crates_io: RefCell<Vec<String>>,
    /// Whether update_lockfile was called
    lockfile_updated: RefCell<bool>,
    /// Search results by crate name
    search_results: RefCell<HashMap<String, Vec<String>>>,
}

impl FakeCargoOps {
    pub fn new() -> Self {
        Self::default()
    }

    /// Set search results for a crate
    pub fn with_search_results(self, crate_name: impl Into<String>, versions: Vec<String>) -> Self {
        self.search_results
            .borrow_mut()
            .insert(crate_name.into(), versions);
        self
    }

    /// Returns the list of crates published to a private registry, in order
    pub fn published_registry(&self) -> Vec<(String, String)> {
        self.published.borrow().clone()
    }

    /// Returns the list of crates published to crates.io, in order
    pub fn published_crates_io(&self) -> Vec<String> {
        self.published_crates_io.borrow().clone()
    }
}

impl CargoOps for FakeCargoOps {
    fn update_lockfile(&self) -> Result<()> {
        *self.lockfile_updated.borrow_mut() = true;
        Ok(())
    }

    fn publish(&self, crate_name: &str, registry: &str, _dry_run: bool) -> Result<()> {
        self.published
            .borrow_mut()
            .push((crate_name.to_string(), registry.to_string()));
        Ok(())
    }

    fn publish_crates_io(&self, crate_name: &str, _dry_run: bool) -> Result<()> {
        self.published_crates_io
            .borrow_mut()
            .push(crate_name.to_string());
        Ok(())
    }

    fn publish_at_path(&self, _manifest_path: &Path, registry: &str, _dry_run: bool) -> Result<()> {
        self.published
            .borrow_mut()
            .push(("from_path".to_string(), registry.to_string()));
        Ok(())
    }

    fn search(&self, crate_name: &str, _registry: &str) -> Result<Vec<String>> {
        Ok(self
            .search_results
            .borrow()
            .get(crate_name)
            .cloned()
            .unwrap_or_default())
    }
}
