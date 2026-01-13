//! Real file system operations

use super::super::FileOps;
use miette::{IntoDiagnostic, Result};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Real file system operations
pub(crate) struct RealFileOps;

impl FileOps for RealFileOps {
    fn read(&self, path: &Path) -> Result<String> {
        std::fs::read_to_string(path).into_diagnostic()
    }

    fn write(&self, path: &Path, content: &str) -> Result<()> {
        std::fs::write(path, content).into_diagnostic()
    }

    fn append(&self, path: &Path, content: &str) -> Result<()> {
        let mut file = OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
            .into_diagnostic()?;
        writeln!(file, "{}", content).into_diagnostic()
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn create_dir_all(&self, path: &Path) -> Result<()> {
        std::fs::create_dir_all(path).into_diagnostic()
    }

    fn read_dir(&self, path: &Path) -> Result<Vec<PathBuf>> {
        let entries = std::fs::read_dir(path).into_diagnostic()?;
        entries
            .map(|entry| entry.map(|e| e.path()).into_diagnostic())
            .collect()
    }

    fn remove_file(&self, path: &Path) -> Result<()> {
        std::fs::remove_file(path).into_diagnostic()
    }
}
