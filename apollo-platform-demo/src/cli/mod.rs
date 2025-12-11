//! Command-line interface.
//!
//! This module uses `clap` for argument parsing with the derive API. The pattern shown:
//!
//! - **Default command** - Running without a subcommand starts the server with defaults.
//! - **Subcommands** - `serve` for running the server, `config schema` and `errors catalog`
//!   for introspection.
//! - **Async dispatch** - The `run` method is async to support the server's async runtime.

mod config;
mod errors;
mod serve;

use clap::{Parser, Subcommand};
use miette::Result;

#[derive(Parser)]
#[command(name = "apollo-platform-demo")]
#[command(about = "MCP server for Apollo platform crate discovery")]
pub struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Run the MCP server
    Serve(serve::ServeArgs),
    /// Configuration management commands
    #[command(subcommand)]
    Config(config::ConfigCommand),
    /// Error catalog commands
    #[command(subcommand)]
    Errors(errors::ErrorsCommand),
}

impl Cli {
    pub async fn run(self) -> Result<()> {
        match self.command {
            // No subcommand means "serve" with default arguments.
            None => serve::ServeArgs::default().run().await,
            Some(Command::Serve(args)) => args.run().await,
            Some(Command::Config(cmd)) => cmd.run(),
            Some(Command::Errors(cmd)) => cmd.run(),
        }
    }
}
