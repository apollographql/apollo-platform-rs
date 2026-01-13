//! Fake file system for testing

use crate::services::FileOps;
use miette::{Result, miette};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// In-memory file system for testing
///
/// Stores files as strings in a HashMap, allowing deterministic tests
/// without touching the real filesystem.
#[derive(Default)]
pub struct FakeFileOps {
    files: RefCell<HashMap<PathBuf, String>>,
    dirs: RefCell<HashSet<PathBuf>>,
}

impl FakeFileOps {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a FakeFileOps with initial files
    pub fn with_files(
        files: impl IntoIterator<Item = (impl Into<PathBuf>, impl Into<String>)>,
    ) -> Self {
        let fs = Self::new();
        for (path, content) in files {
            let path = path.into();
            // Auto-create parent directories
            if let Some(parent) = path.parent() {
                fs.dirs.borrow_mut().insert(parent.to_path_buf());
            }
            fs.files.borrow_mut().insert(path, content.into());
        }
        fs
    }

    /// Get the current contents of a file (for test assertions)
    pub fn get(&self, path: &Path) -> Option<String> {
        self.files.borrow().get(path).cloned()
    }
}

impl FileOps for FakeFileOps {
    fn read(&self, path: &Path) -> Result<String> {
        self.files
            .borrow()
            .get(path)
            .cloned()
            .ok_or_else(|| miette!("File not found: {}", path.display()))
    }

    fn write(&self, path: &Path, content: &str) -> Result<()> {
        self.files
            .borrow_mut()
            .insert(path.to_path_buf(), content.to_string());
        Ok(())
    }

    fn append(&self, path: &Path, content: &str) -> Result<()> {
        let mut files = self.files.borrow_mut();
        let existing = files.get(path).cloned().unwrap_or_default();
        files.insert(path.to_path_buf(), format!("{}{}\n", existing, content));
        Ok(())
    }

    fn exists(&self, path: &Path) -> bool {
        self.files.borrow().contains_key(path) || self.dirs.borrow().contains(path)
    }

    fn create_dir_all(&self, path: &Path) -> Result<()> {
        // Add the directory and all parents
        let mut current = path.to_path_buf();
        loop {
            self.dirs.borrow_mut().insert(current.clone());
            match current.parent() {
                Some(parent) if !parent.as_os_str().is_empty() => {
                    current = parent.to_path_buf();
                }
                _ => break,
            }
        }
        Ok(())
    }

    fn read_dir(&self, path: &Path) -> Result<Vec<PathBuf>> {
        let files = self.files.borrow();
        let entries: Vec<PathBuf> = files
            .keys()
            .filter(|file_path| file_path.parent() == Some(path))
            .cloned()
            .collect();
        Ok(entries)
    }

    fn remove_file(&self, path: &Path) -> Result<()> {
        self.files
            .borrow_mut()
            .remove(path)
            .ok_or_else(|| miette!("File not found: {}", path.display()))?;
        Ok(())
    }
}
