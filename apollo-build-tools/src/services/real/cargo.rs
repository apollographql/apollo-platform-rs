//! Real cargo operations using subprocess calls

use super::super::CargoOps;
use miette::{IntoDiagnostic, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Real cargo operations using subprocess calls
pub(crate) struct RealCargoOps {
    workspace_root: PathBuf,
}

impl RealCargoOps {
    pub(crate) fn new(workspace_root: PathBuf) -> Self {
        Self { workspace_root }
    }

    /// Set up registry token environment variable for a cargo command
    fn setup_registry_token(cmd: &mut Command, registry: &str) {
        if let Ok(token) = std::env::var("CARGO_REGISTRY_TOKEN") {
            let registry_env_name = format!(
                "CARGO_REGISTRIES_{}_TOKEN",
                registry.to_uppercase().replace('-', "_")
            );
            cmd.env(&registry_env_name, token);
        }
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

        let mut cmd = Command::new("cargo");
        cmd.args(&args).current_dir(&self.workspace_root);
        Self::setup_registry_token(&mut cmd, registry);

        let output = cmd.output().into_diagnostic()?;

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

    fn publish_crates_io(&self, crate_name: &str, dry_run: bool) -> Result<()> {
        let mut args = vec!["publish", "-p", crate_name];

        if dry_run {
            args.push("--dry-run");
        }

        let output = Command::new("cargo")
            .args(&args)
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if stderr.contains("already exists on crates.io index") {
                return Ok(());
            }
            bail!(
                "Failed to publish crate '{}' to crates.io: {}",
                crate_name,
                stderr
            );
        }

        Ok(())
    }

    fn publish_at_path(&self, manifest_path: &Path, registry: &str, dry_run: bool) -> Result<()> {
        let mut cmd = Command::new("cargo");
        cmd.args(["publish", "--registry", registry, "--manifest-path"])
            .arg(manifest_path)
            .arg("--allow-dirty"); // Allow because we modify Cargo.toml

        if dry_run {
            cmd.arg("--dry-run");
        }

        Self::setup_registry_token(&mut cmd, registry);

        let output = cmd.output().into_diagnostic()?;

        if !output.status.success() {
            bail!(
                "Failed to publish from '{}' to registry '{}': {}",
                manifest_path.display(),
                registry,
                String::from_utf8_lossy(&output.stderr)
            );
        }

        Ok(())
    }

    fn search(&self, crate_name: &str, registry: &str) -> Result<Vec<String>> {
        let output = Command::new("cargo")
            .args([
                "search",
                crate_name,
                "--registry",
                registry,
                "--limit",
                "100",
            ])
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            return Ok(Vec::new());
        }

        Ok(parse_cargo_search_output(
            &String::from_utf8_lossy(&output.stdout),
            crate_name,
        ))
    }

    fn search_crates_io(&self, crate_name: &str) -> Result<Vec<String>> {
        let output = Command::new("cargo")
            .args(["search", crate_name, "--limit", "100"])
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            return Ok(Vec::new());
        }

        Ok(parse_cargo_search_output(
            &String::from_utf8_lossy(&output.stdout),
            crate_name,
        ))
    }

    fn list_owners(&self, crate_name: &str) -> Result<Vec<String>> {
        let output = Command::new("cargo")
            .args(["owner", "--list", crate_name])
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            bail!(
                "Failed to list owners of '{}': {}",
                crate_name,
                String::from_utf8_lossy(&output.stderr)
            );
        }

        Ok(parse_cargo_owner_list(&String::from_utf8_lossy(
            &output.stdout,
        )))
    }

    fn add_owner(&self, crate_name: &str, owner: &str) -> Result<()> {
        let output = Command::new("cargo")
            .args(["owner", "--add", owner, crate_name])
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if stderr.contains("is already an owner") {
                return Ok(());
            }
            bail!(
                "Failed to add owner '{}' to '{}': {}",
                owner,
                crate_name,
                stderr
            );
        }

        Ok(())
    }
}

/// Each line of `cargo owner --list` is `<login> (<display name>)`.
fn parse_cargo_owner_list(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_string)
        .collect()
}

fn parse_cargo_search_output(stdout: &str, crate_name: &str) -> Vec<String> {
    stdout
        .lines()
        .filter_map(|line| {
            if !line.starts_with(crate_name) {
                return None;
            }
            let version_part = line.split('=').nth(1)?.trim();
            let version_str = version_part.split('#').next()?.trim();
            Some(version_str.trim_matches('"').to_string())
        })
        .collect()
}
