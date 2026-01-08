mod changelog_rollup;
mod cmd;
mod commits;
mod core;
mod release_plan;
mod version;
mod workspace;

use clap::{Parser, Subcommand};
use core::services::Context;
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
    /// Manage changelog entries
    #[command(subcommand)]
    Changeset(cmd::changeset::ChangesetCommands),

    /// Validation commands for CI
    #[command(subcommand)]
    Check(cmd::check::CheckCommands),

    /// Workspace information and introspection
    #[command(subcommand)]
    Info(cmd::info::InfoCommands),

    /// Pull request management
    #[command(subcommand)]
    Pr(cmd::pr::PrCommands),

    /// Release management
    #[command(subcommand)]
    Release(cmd::release::ReleaseCommands),
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    let workspace_root = cli
        .workspace
        .unwrap_or_else(|| std::env::current_dir().expect("Failed to get current directory"));

    let ctx = Context::real(workspace_root);

    match cli.command {
        Commands::Changeset(cmd) => cmd.run(&ctx),
        Commands::Check(cmd) => cmd.run(&ctx),
        Commands::Info(cmd) => cmd.run(&ctx),
        Commands::Pr(cmd) => cmd.run(&ctx),
        Commands::Release(cmd) => cmd.run(&ctx),
    }
}
