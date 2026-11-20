mod changelog_rollup;
mod cmd;
mod commits;
mod policy;
mod release_plan;
mod services;
mod support;
mod version;
mod workspace;

use clap::{Parser, Subcommand, ValueEnum};
use miette::Result;
use serde::Deserialize;
use std::path::PathBuf;

use crate::services::CiConfig;
use crate::services::Context;
use crate::services::PublishConfig;
use crate::support::refusal::Refusal;

/// Publishing strategy for crate dependencies
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PublishStrategy {
    /// Use crates.io references: `{ version = "1.0.0" }`
    CratesIo,
    /// Use private registry references: `{ version = "1.0.0", registry = "name" }`
    Registry,
}

/// Parse a ValueEnum, treating empty strings as missing (for env vars set to empty)
fn parse_non_empty<T: ValueEnum + Clone + Send + Sync + 'static>(
    s: &str,
) -> Result<T, clap::error::Error> {
    if s.is_empty() {
        return Err(clap::error::Error::new(
            clap::error::ErrorKind::InvalidValue,
        ));
    }
    T::from_str(s, true).map_err(|e| {
        let mut err = clap::error::Error::new(clap::error::ErrorKind::InvalidValue);
        err.insert(
            clap::error::ContextKind::InvalidValue,
            clap::error::ContextValue::String(e.to_string()),
        );
        err
    })
}

#[derive(Parser)]
#[command(name = "apollo-build-tools")]
#[command(about = "Build and development tools for apollo-platform-rs workspace")]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Path to workspace root (defaults to current directory)
    #[arg(long, global = true)]
    workspace: Option<PathBuf>,

    /// Enable CI mode (error annotations, job summaries)
    #[arg(long, global = true, env = "CI")]
    ci: bool,

    /// Path to write job summaries (requires --ci)
    #[arg(long, global = true, env = "GITHUB_STEP_SUMMARY")]
    summary_file: Option<PathBuf>,

    /// Path to write GitHub Actions step outputs
    #[arg(long, global = true, env = "GITHUB_OUTPUT")]
    github_output_file: Option<PathBuf>,

    /// GitHub repository (owner/repo) for changelog links
    #[arg(long, global = true, env = "GITHUB_REPOSITORY")]
    github_repo: Option<String>,

    /// Publishing strategy for crate dependencies
    #[arg(long, global = true, env = "CARGO_PUBLISH_STRATEGY", value_enum, value_parser = parse_non_empty::<PublishStrategy>)]
    publish_strategy: Option<PublishStrategy>,

    /// Registry name for publishing (required for registry publish strategy)
    #[arg(long, global = true, env = "CARGO_REGISTRY_NAME")]
    registry_name: Option<String>,
}

#[derive(Subcommand)]
enum Commands {
    /// Manage changelog entries
    #[command(subcommand)]
    Changeset(cmd::changeset::ChangesetCommands),

    /// Validation commands for CI
    #[command(subcommand)]
    Check(cmd::check::CheckCommands),

    /// Workspace information and introspection
    #[command(subcommand)]
    Info(cmd::info::InfoCommands),

    /// Repository rules declared in .build-tools/config.toml
    #[command(subcommand)]
    Policy(cmd::policy::PolicyCommands),

    /// Publish external git dependencies to private registry
    PublishExternal(cmd::publish_external::PublishExternalCmd),

    /// Release management
    #[command(subcommand)]
    Release(cmd::release::ReleaseCommands),
}

/// Exits 0 on success, 1 on an error (including bad arguments) and 2 when a
/// guard refuses. `policy check` also exits 2 on drift.
fn main() {
    let cli = Cli::try_parse().unwrap_or_else(|error| {
        // Printing help or the version isn't an error.
        let code = if error.use_stderr() { 1 } else { 0 };
        let _ = error.print();
        std::process::exit(code)
    });

    let workspace_root = cli
        .workspace
        .unwrap_or_else(|| std::env::current_dir().expect("Failed to get current directory"));

    let ci_config = CiConfig {
        enabled: cli.ci,
        summary_file: cli.summary_file,
        github_output_file: cli.github_output_file,
    };

    let publish_config = PublishConfig {
        strategy: cli.publish_strategy,
        registry_name: cli.registry_name,
    };

    let ctx = Context::with_config(workspace_root, ci_config, publish_config, cli.github_repo);

    let outcome: Result<i32> = match cli.command {
        Commands::Changeset(cmd) => cmd.run(&ctx).map(|()| 0),
        Commands::Check(cmd) => cmd.run(&ctx).map(|()| 0),
        Commands::Info(cmd) => cmd.run(&ctx).map(|()| 0),
        Commands::Policy(cmd) => cmd.run(&ctx),
        Commands::PublishExternal(cmd) => cmd.run(&ctx).map(|()| 0),
        Commands::Release(cmd) => cmd.run(&ctx).map(|()| 0),
    };
    std::process::exit(outcome.unwrap_or_else(|error| {
        eprintln!("Error: {error:?}");
        Refusal::exit_code(&error)
    }))
}
