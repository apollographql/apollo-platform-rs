//! Command-line interface.
//!
//! This module uses `clap` for argument parsing with the derive API. The pattern shown:
//!
//! - **Default command** - Running without a subcommand starts the server with defaults.
//! - **Subcommands** - `serve` for running the server, `config schema` and `errors catalog`
//!   for introspection.
//! - **Async dispatch** - The `run` method is async to support the server's async runtime.

mod client;
mod config;
mod errors;
mod init;
mod serve;

use clap::{Parser, Subcommand};
use miette::Result;

#[derive(Parser)]
#[command(name = "apollo-platform-demo")]
#[command(about = "MCP server for Apollo platform crate discovery")]
pub(crate) struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Run the MCP server
    Serve(serve::ServeArgs),
    /// Connect to the MCP server as a client (for testing trace propagation)
    Client(client::ClientArgs),
    /// Initialize a new configuration with schema for editor autocompletion
    Init(init::InitArgs),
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
            Some(Command::Client(args)) => args.run().await,
            Some(Command::Init(args)) => args.run(),
            Some(Command::Config(cmd)) => cmd.run(),
            Some(Command::Errors(cmd)) => cmd.run(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_parses_no_args() {
        let cli = Cli::try_parse_from(["apollo-platform-demo"]).unwrap();
        assert!(cli.command.is_none());
    }

    #[test]
    fn cli_parses_serve_command() {
        let cli = Cli::try_parse_from(["apollo-platform-demo", "serve"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Serve(_))));
    }

    #[test]
    fn cli_parses_serve_with_config() {
        // Just verify it parses successfully - can't access private fields
        let cli =
            Cli::try_parse_from(["apollo-platform-demo", "serve", "-c", "custom.yaml"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Serve(_))));
    }

    #[test]
    fn cli_parses_init_command() {
        let cli = Cli::try_parse_from(["apollo-platform-demo", "init"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Init(_))));
    }

    #[test]
    fn cli_parses_init_with_force() {
        // Just verify it parses successfully - can't access private fields
        let cli = Cli::try_parse_from(["apollo-platform-demo", "init", "--force"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Init(_))));
    }

    #[test]
    fn cli_parses_config_schema() {
        let cli = Cli::try_parse_from(["apollo-platform-demo", "config", "schema"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Config(config::ConfigCommand::Schema))
        ));
    }

    #[test]
    fn cli_parses_errors_catalog() {
        let cli = Cli::try_parse_from(["apollo-platform-demo", "errors", "catalog"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Errors(errors::ErrorsCommand::Catalog { .. }))
        ));
    }

    #[test]
    fn cli_parses_errors_catalog_json() {
        let cli = Cli::try_parse_from(["apollo-platform-demo", "errors", "catalog", "-o", "json"])
            .unwrap();
        if let Some(Command::Errors(errors::ErrorsCommand::Catalog { format })) = cli.command {
            assert!(matches!(format, errors::OutputFormat::Json));
        } else {
            panic!("expected Errors Catalog command");
        }
    }

    #[test]
    fn cli_parses_client_command() {
        let cli = Cli::try_parse_from(["apollo-platform-demo", "client"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Client(_))));
    }

    #[test]
    fn cli_parses_client_with_tool() {
        let cli = Cli::try_parse_from([
            "apollo-platform-demo",
            "client",
            "-t",
            "calculator/add",
            "-a",
            r#"{"a": 1, "b": 2}"#,
        ])
        .unwrap();
        assert!(matches!(cli.command, Some(Command::Client(_))));
    }

    #[test]
    fn cli_help_works() {
        // Verify the CLI structure is valid
        Cli::command().debug_assert();
    }
}
