mod changelog_rollup;
mod cmd;
mod commits;
mod core;
mod release_plan;
mod version;
mod workspace;

use clap::{Parser, Subcommand};
use miette::Result;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "apollo-build-tools")]
#[command(about = "Build and development tools for apollo-platform-rs workspace")]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Path to workspace root (defaults to current directory)
    #[arg(long, global = true)]
    workspace: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Commands {
    /// Changelog management (preview, rollup)
    #[command(subcommand)]
    Changelog(cmd::changelog::ChangelogCommands),

    /// Changeset management (generate, list)
    #[command(subcommand)]
    Changeset(cmd::changeset::ChangesetCommands),

    /// Pull request management
    #[command(subcommand)]
    Pr(cmd::pr::PrCommands),

    /// Release management
    #[command(subcommand)]
    Release(cmd::release::ReleaseCommands),

    /// Workspace utilities
    #[command(subcommand)]
    Workspace(cmd::workspace::WorkspaceCommands),

    /// Validation commands
    #[command(subcommand)]
    Validate(cmd::validate::ValidateCommands),
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    let workspace_root = cli
        .workspace
        .unwrap_or_else(|| std::env::current_dir().expect("Failed to get current directory"));

    match cli.command {
        Commands::Changelog(cmd) => cmd.run(&workspace_root),
        Commands::Changeset(cmd) => cmd.run(&workspace_root),
        Commands::Pr(cmd) => cmd.run(&workspace_root),
        Commands::Release(cmd) => cmd.run(&workspace_root),
        Commands::Workspace(cmd) => cmd.run(&workspace_root),
        Commands::Validate(cmd) => cmd.run(&workspace_root),
    }
}
