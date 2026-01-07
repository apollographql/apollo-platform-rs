//! Cargo operations

use crate::core::config::RegistryConfig;
use miette::{IntoDiagnostic, Result, bail};
use std::path::Path;
use std::process::Command;

/// Update Cargo.lock file to reflect current Cargo.toml versions
///
/// This runs `cargo update --workspace` to regenerate the lock file
/// after version bumps in Cargo.toml files.
pub(crate) fn update_lockfile(workspace_root: &Path) -> Result<()> {
    let output = Command::new("cargo")
        .args(["update", "--workspace"])
        .current_dir(workspace_root)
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

/// Configure Cargo to use a private registry
///
/// Appends registry configuration to `~/.cargo/config.toml`.
pub(crate) fn configure_registry(registry: &RegistryConfig) -> Result<()> {
    let cargo_home = cargo_home()?;
    let config_path = cargo_home.join("config.toml");

    // Read existing config or start fresh
    let mut content = std::fs::read_to_string(&config_path).unwrap_or_default();

    // Check if this registry is already configured
    let registry_section = format!("[registries.{}]", registry.name);
    if content.contains(&registry_section) {
        // Already configured
        return Ok(());
    }

    // Append registry configuration
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str(&format!(
        "\n{}\nindex = \"{}\"\n",
        registry_section, registry.index_url
    ));

    // Ensure directory exists
    std::fs::create_dir_all(&cargo_home).into_diagnostic()?;

    std::fs::write(&config_path, content).into_diagnostic()?;

    Ok(())
}

/// Set up registry authentication from provider-specific environment variables
///
/// Detects the registry provider from the index URL and looks for the appropriate
/// token environment variable. Currently supports:
/// - Cloudsmith: looks for `CLOUDSMITH_API_TOKEN`
///
/// Returns the environment variable name and value to set, or None if no token found.
pub(crate) fn detect_registry_token(registry: &RegistryConfig) -> Option<(String, String)> {
    // Determine provider from index URL
    let token = if registry.index_url.contains("cloudsmith.io") {
        std::env::var("CLOUDSMITH_API_TOKEN").ok()
    } else {
        None
    };

    token.map(|t| {
        // Convert registry name to env var format: apollo-internal -> APOLLO_INTERNAL
        let name_upper = registry.name.to_uppercase().replace('-', "_");
        let env_var = format!("CARGO_REGISTRIES_{}_TOKEN", name_upper);
        (env_var, t)
    })
}

/// Get the Cargo home directory
fn cargo_home() -> Result<std::path::PathBuf> {
    std::env::var("CARGO_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|_| {
            std::env::var("HOME").map(|h| std::path::PathBuf::from(h).join(".cargo"))
        })
        .map_err(|_| miette::miette!("Could not determine CARGO_HOME or HOME directory"))
}

/// Publish a crate to a registry
///
/// Runs `cargo publish --registry <registry> -p <crate>` to publish
/// the crate to the specified registry.
pub(crate) fn publish_crate(
    workspace_root: &Path,
    crate_name: &str,
    registry: &str,
    dry_run: bool,
) -> Result<()> {
    let mut args = vec!["publish", "--registry", registry, "-p", crate_name];

    if dry_run {
        args.push("--dry-run");
    }

    let output = Command::new("cargo")
        .args(&args)
        .current_dir(workspace_root)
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
