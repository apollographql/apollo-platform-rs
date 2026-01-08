//! Fake file system for testing

use crate::core::services::FileOps;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_write() {
        let fs = FakeFileOps::new();
        let path = Path::new("/test/file.txt");

        fs.write(path, "hello").unwrap();
        assert_eq!(fs.read(path).unwrap(), "hello");
    }

    #[test]
    fn test_read_nonexistent() {
        let fs = FakeFileOps::new();
        let result = fs.read(Path::new("/nonexistent"));
        assert!(result.is_err());
    }

    #[test]
    fn test_exists() {
        let fs = FakeFileOps::new();
        let path = Path::new("/test/file.txt");

        assert!(!fs.exists(path));
        fs.write(path, "content").unwrap();
        assert!(fs.exists(path));
    }

    #[test]
    fn test_append() {
        let fs = FakeFileOps::new();
        let path = Path::new("/test/file.txt");

        fs.append(path, "line1").unwrap();
        fs.append(path, "line2").unwrap();

        let content = fs.read(path).unwrap();
        assert!(content.contains("line1"));
        assert!(content.contains("line2"));
    }

    #[test]
    fn test_create_dir_all() {
        let fs = FakeFileOps::new();
        let path = Path::new("/a/b/c");

        fs.create_dir_all(path).unwrap();

        assert!(fs.exists(path));
        assert!(fs.exists(Path::new("/a/b")));
        assert!(fs.exists(Path::new("/a")));
    }

    #[test]
    fn test_read_dir() {
        let fs = FakeFileOps::with_files([
            ("/dir/file1.txt", "content1"),
            ("/dir/file2.txt", "content2"),
            ("/other/file3.txt", "content3"),
        ]);

        let entries = fs.read_dir(Path::new("/dir")).unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries.contains(&PathBuf::from("/dir/file1.txt")));
        assert!(entries.contains(&PathBuf::from("/dir/file2.txt")));
    }

    #[test]
    fn test_remove_file() {
        let fs = FakeFileOps::new();
        let path = Path::new("/test/file.txt");

        fs.write(path, "content").unwrap();
        assert!(fs.exists(path));

        fs.remove_file(path).unwrap();
        assert!(!fs.exists(path));
    }

    #[test]
    fn test_with_files() {
        let fs = FakeFileOps::with_files([("/a/b.txt", "hello"), ("/c/d.txt", "world")]);

        assert_eq!(fs.read(Path::new("/a/b.txt")).unwrap(), "hello");
        assert_eq!(fs.read(Path::new("/c/d.txt")).unwrap(), "world");
    }
}
