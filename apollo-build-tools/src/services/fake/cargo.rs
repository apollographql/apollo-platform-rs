//! Fake cargo operations for testing

use crate::services::CargoOps;
use miette::Result;
use std::cell::RefCell;

/// In-memory cargo operations for testing
#[derive(Default)]
pub struct FakeCargoOps {
    /// Published crates (name, registry)
    published: RefCell<Vec<(String, String)>>,
    /// Whether update_lockfile was called
    lockfile_updated: RefCell<bool>,
}

impl FakeCargoOps {
    pub fn new() -> Self {
        Self::default()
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
}
