//! Fake file system for testing

use crate::services::FileOps;
use miette::{Result, miette};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Default)]
struct FakeFileState {
    files: HashMap<PathBuf, String>,
    dirs: HashSet<PathBuf>,
}

/// In-memory file system for testing
///
/// Stores files as strings in a HashMap, allowing deterministic tests
/// without touching the real filesystem.
///
/// Clone before passing to `Context` to retain a handle for assertions:
/// ```ignore
/// let fs = FakeFileOps::with_files([("/path/to/file", "content")]);
/// let fs_ref = fs.clone();
/// let ctx = Context::test_with_all_fakes(..., fs, ...);
/// cmd.run(&ctx).unwrap();
/// assert_eq!(fs_ref.get(Path::new("/path/to/file")).unwrap(), "new content");
/// ```
#[derive(Clone, Default)]
pub struct FakeFileOps {
    state: Rc<RefCell<FakeFileState>>,
}

impl FakeFileOps {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a `FakeFileOps` pre-populated with files.
    pub fn with_files(
        files: impl IntoIterator<Item = (impl Into<PathBuf>, impl Into<String>)>,
    ) -> Self {
        let fs = Self::new();
        for (path, content) in files {
            let path: PathBuf = path.into();
            if let Some(parent) = path.parent() {
                fs.state.borrow_mut().dirs.insert(parent.to_path_buf());
            }
            fs.state.borrow_mut().files.insert(path, content.into());
        }
        fs
    }

    /// Create a `FakeFileOps` with empty directories pre-created.
    pub fn with_dirs(dirs: impl IntoIterator<Item = impl Into<PathBuf>>) -> Self {
        let fs = Self::new();
        for dir in dirs {
            fs.state.borrow_mut().dirs.insert(dir.into());
        }
        fs
    }

    /// Get the current contents of a file (for test assertions).
    pub fn get(&self, path: &Path) -> Option<String> {
        self.state.borrow().files.get(path).cloned()
    }
}

impl FileOps for FakeFileOps {
    fn read(&self, path: &Path) -> Result<String> {
        self.state
            .borrow()
            .files
            .get(path)
            .cloned()
            .ok_or_else(|| miette!("File not found: {}", path.display()))
    }

    fn write(&self, path: &Path, content: &str) -> Result<()> {
        self.state
            .borrow_mut()
            .files
            .insert(path.to_path_buf(), content.to_string());
        Ok(())
    }

    fn append(&self, path: &Path, content: &str) -> Result<()> {
        let mut state = self.state.borrow_mut();
        let existing = state.files.get(path).cloned().unwrap_or_default();
        state
            .files
            .insert(path.to_path_buf(), format!("{}{}\n", existing, content));
        Ok(())
    }

    fn exists(&self, path: &Path) -> bool {
        let state = self.state.borrow();
        state.files.contains_key(path) || state.dirs.contains(path)
    }

    fn read_dir(&self, path: &Path) -> Result<Vec<PathBuf>> {
        let state = self.state.borrow();
        Ok(state
            .files
            .keys()
            .filter(|p| p.parent() == Some(path))
            .cloned()
            .collect())
    }

    fn remove_file(&self, path: &Path) -> Result<()> {
        self.state
            .borrow_mut()
            .files
            .remove(path)
            .ok_or_else(|| miette!("File not found: {}", path.display()))?;
        Ok(())
    }
}
