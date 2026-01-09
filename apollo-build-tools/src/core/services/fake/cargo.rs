//! Fake cargo operations for testing

use crate::core::services::CargoOps;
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

    /// Get crates that were published during the test
    pub fn published(&self) -> Vec<(String, String)> {
        self.published.borrow().clone()
    }

    /// Check if lockfile was updated
    pub fn lockfile_updated(&self) -> bool {
        *self.lockfile_updated.borrow()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_publish_tracking() {
        let cargo = FakeCargoOps::new();

        cargo.publish("my-crate", "crates-io", false).unwrap();
        cargo.publish("other-crate", "private", false).unwrap();

        let published = cargo.published();
        assert_eq!(published.len(), 2);
        assert_eq!(published[0], ("my-crate".to_string(), "crates-io".to_string()));
    }

    #[test]
    fn test_lockfile_update() {
        let cargo = FakeCargoOps::new();

        assert!(!cargo.lockfile_updated());
        cargo.update_lockfile().unwrap();
        assert!(cargo.lockfile_updated());
    }
}
