//! Real cargo operations using subprocess calls

use super::super::CargoOps;
use miette::{IntoDiagnostic, Result, bail};
use std::path::PathBuf;
use std::process::Command;

/// Real cargo operations using subprocess calls
pub struct RealCargoOps {
    workspace_root: PathBuf,
}

impl RealCargoOps {
    pub fn new(workspace_root: PathBuf) -> Self {
        Self { workspace_root }
    }
}

impl CargoOps for RealCargoOps {
    fn update_lockfile(&self) -> Result<()> {
        let output = Command::new("cargo")
            .args(["update", "--workspace"])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            bail!(
                "Failed to update Cargo.lock: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        Ok(())
    }

    fn publish(&self, crate_name: &str, registry: &str, dry_run: bool) -> Result<()> {
        let mut args = vec!["publish", "--registry", registry, "-p", crate_name];

        if dry_run {
            args.push("--dry-run");
        }

        let output = Command::new("cargo")
            .args(&args)
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            bail!(
                "Failed to publish crate '{}' to registry '{}': {}",
                crate_name,
                registry,
                String::from_utf8_lossy(&output.stderr)
            );
        }

        Ok(())
    }
}
