//! Set up Cargo registry configuration
//!
//! Configures Cargo to use the private registry defined in .release.toml
//! and sets up authentication from provider-specific environment variables.

use crate::core::cargo;
use crate::core::config::ReleaseConfig;
use clap::Args;
use colored::Colorize;
use miette::Result;
use std::path::Path;

/// Set up Cargo registry configuration
///
/// Configures ~/.cargo/config.toml with the registry defined in .release.toml
/// and sets up authentication from provider-specific environment variables.
///
/// For Cloudsmith registries, set CLOUDSMITH_API_TOKEN in the environment.
#[derive(Args)]
pub struct SetupRegistryCmd;

impl SetupRegistryCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let config = ReleaseConfig::load(workspace_root)?;

        let registry = match config.registry() {
            Some(r) => r,
            None => {
                println!(
                    "{}",
                    "No registry configured in .release.toml (strategy is not 'registry')".yellow()
                );
                return Ok(());
            }
        };

        // Configure Cargo with registry index
        cargo::configure_registry(registry)?;
        println!(
            "  {} registry '{}' in ~/.cargo/config.toml",
            "Configured".green(),
            registry.name
        );

        // Detect and set up authentication token
        if let Some((env_var, _token)) = cargo::detect_registry_token(registry) {
            // In CI, we need to export this to GITHUB_ENV
            // The token is already in the environment, we just need to map it
            if let Ok(github_env) = std::env::var("GITHUB_ENV") {
                let entry = format!("{}={}\n", env_var, _token);
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&github_env)
                    .and_then(|mut f| std::io::Write::write_all(&mut f, entry.as_bytes()))
                    .ok();
                println!(
                    "  {} {} (exported to GITHUB_ENV)",
                    "Set".green(),
                    env_var
                );
            } else {
                // Not in GitHub Actions, just verify the token is available
                println!(
                    "  {} {} (from provider token)",
                    "Found".green(),
                    env_var
                );
            }
        } else {
            println!(
                "  {} No provider token found (looking for CLOUDSMITH_API_TOKEN)",
                "Warning:".yellow()
            );
        }

        println!();
        println!("{}", "Registry setup complete.".green().bold());

        Ok(())
    }
}
