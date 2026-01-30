//! Binary entrypoint for the Apollo Platform Demo server.
//!
//! The binary is intentionally minimal - it parses CLI arguments and delegates to the appropriate
//! command handler. All logic lives in modules to keep this file simple and testable.
//!
//! # Module Organization
//!
//! - `cli`: Command-line argument parsing and subcommand dispatch
//! - `config`: Configuration types and loading (uses `apollo-configuration`)
//! - `server`: HTTP server setup with middleware stack

use clap::Parser;
use miette::Result;

mod auth;
mod cli;
mod config;
mod mcp;
mod server;

#[tokio::main]
async fn main() -> Result<()> {
    cli::Cli::parse().run().await
}
