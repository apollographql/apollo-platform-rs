//! File system operations trait

use miette::Result;
use std::path::{Path, PathBuf};

/// File system operations
///
/// This trait abstracts filesystem calls, enabling testing without
/// actual file I/O.
pub(crate) trait FileOps {
    /// Read file contents as string
    fn read(&self, path: &Path) -> Result<String>;

    /// Write string contents to file
    fn write(&self, path: &Path, content: &str) -> Result<()>;

    /// Append string contents to file (creates if doesn't exist)
    fn append(&self, path: &Path, content: &str) -> Result<()>;

    /// Check if path exists
    fn exists(&self, path: &Path) -> bool;

    /// Create directory and all parent directories
    fn create_dir_all(&self, path: &Path) -> Result<()>;

    /// Read directory contents, returning paths of entries
    fn read_dir(&self, path: &Path) -> Result<Vec<PathBuf>>;

    /// Remove a file
    fn remove_file(&self, path: &Path) -> Result<()>;
}
