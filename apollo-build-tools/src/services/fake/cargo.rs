//! Fake cargo operations for testing

use crate::services::CargoOps;
use miette::Result;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Default)]
struct FakeCargoState {
    published: Vec<(String, String)>,
    published_crates_io: Vec<String>,
    published_crates_io_at_path: Vec<PathBuf>,
    /// Combined log of crate names published to crates.io in call order.
    /// Populated by both `publish_crates_io` (direct) and `publish_crates_io_at_path`
    /// (path's parent directory name used as crate name).
    crates_io_publish_log: Vec<String>,
    owners_added: Vec<(String, String)>,
    lockfile_updated: bool,
    search_results: HashMap<String, Vec<String>>,
    crates_io_search_results: HashMap<String, Vec<String>>,
}

/// In-memory cargo operations for testing
///
/// Clone before passing to `Context` to retain a handle for assertions:
/// ```ignore
/// let cargo = FakeCargoOps::new();
/// let cargo_ref = cargo.clone();
/// let ctx = Context::test_with_all_fakes(..., cargo, ...);
/// cmd.run(&ctx).unwrap();
/// assert!(cargo_ref.published().contains(&("my-crate".into(), "registry".into())));
/// ```
#[derive(Clone, Default)]
pub struct FakeCargoOps {
    state: Rc<RefCell<FakeCargoState>>,
}

impl FakeCargoOps {
    pub fn new() -> Self {
        Self::default()
    }

    /// Set private registry search results for a crate.
    pub fn with_search_results(self, crate_name: impl Into<String>, versions: Vec<String>) -> Self {
        self.state
            .borrow_mut()
            .search_results
            .insert(crate_name.into(), versions);
        self
    }

    /// Set crates.io search results for a crate.
    pub fn with_crates_io_search_results(
        self,
        crate_name: impl Into<String>,
        versions: Vec<String>,
    ) -> Self {
        self.state
            .borrow_mut()
            .crates_io_search_results
            .insert(crate_name.into(), versions);
        self
    }

    /// Crates published via `publish()`: (crate_name, registry).
    pub fn published(&self) -> Vec<(String, String)> {
        self.state.borrow().published.clone()
    }

    /// Whether `update_lockfile()` was called.
    pub fn lockfile_updated(&self) -> bool {
        self.state.borrow().lockfile_updated
    }

    /// Returns the list of crates published to a private registry, in order.
    pub fn published_registry(&self) -> Vec<(String, String)> {
        self.state.borrow().published.clone()
    }

    /// Returns the list of crates published to crates.io, in order.
    pub fn published_crates_io(&self) -> Vec<String> {
        self.state.borrow().published_crates_io.clone()
    }

    /// Returns manifest paths passed to `publish_crates_io_at_path`, in order.
    pub fn published_crates_io_at_path(&self) -> Vec<PathBuf> {
        self.state.borrow().published_crates_io_at_path.clone()
    }

    /// Returns the names of all crates published to crates.io, in call order,
    /// regardless of whether published directly or via a manifest path.
    ///
    /// For at-path publishes the crate name is the parent directory of the
    /// manifest (e.g. `crates/my-crate/Cargo.toml` → `my-crate`).
    pub fn crates_io_publish_log(&self) -> Vec<String> {
        self.state.borrow().crates_io_publish_log.clone()
    }

    /// Returns `(crate_name, owner)` pairs recorded via `add_owner`, in order.
    pub fn owners_added(&self) -> Vec<(String, String)> {
        self.state.borrow().owners_added.clone()
    }
}

impl CargoOps for FakeCargoOps {
    fn update_lockfile(&self) -> Result<()> {
        self.state.borrow_mut().lockfile_updated = true;
        Ok(())
    }

    fn publish(&self, crate_name: &str, registry: &str, _dry_run: bool) -> Result<()> {
        self.state
            .borrow_mut()
            .published
            .push((crate_name.to_string(), registry.to_string()));
        Ok(())
    }

    fn publish_crates_io(&self, crate_name: &str, _dry_run: bool) -> Result<()> {
        let mut state = self.state.borrow_mut();
        state.published_crates_io.push(crate_name.to_string());
        state.crates_io_publish_log.push(crate_name.to_string());
        Ok(())
    }

    fn publish_at_path(&self, _manifest_path: &Path, registry: &str, _dry_run: bool) -> Result<()> {
        self.state
            .borrow_mut()
            .published
            .push(("from_path".to_string(), registry.to_string()));
        Ok(())
    }

    fn publish_crates_io_at_path(&self, manifest_path: &Path, _dry_run: bool) -> Result<()> {
        let name = manifest_path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();
        let mut state = self.state.borrow_mut();
        state
            .published_crates_io_at_path
            .push(manifest_path.to_path_buf());
        state.crates_io_publish_log.push(name);
        Ok(())
    }

    fn search(&self, crate_name: &str, _registry: &str) -> Result<Vec<String>> {
        Ok(self
            .state
            .borrow()
            .search_results
            .get(crate_name)
            .cloned()
            .unwrap_or_default())
    }

    fn search_crates_io(&self, crate_name: &str) -> Result<Vec<String>> {
        Ok(self
            .state
            .borrow()
            .crates_io_search_results
            .get(crate_name)
            .cloned()
            .unwrap_or_default())
    }

    fn add_owner(&self, crate_name: &str, owner: &str) -> Result<()> {
        self.state
            .borrow_mut()
            .owners_added
            .push((crate_name.to_string(), owner.to_string()));
        Ok(())
    }
}
