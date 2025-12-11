//! Server startup command.

use std::path::PathBuf;

use clap::Args;
use miette::Result;
use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt, util::SubscriberInitExt};

use crate::config::Config;
use crate::server;

const DEFAULT_CONFIG_PATH: &str = "config.yaml";

#[derive(Args)]
pub struct ServeArgs {
    /// Path to configuration file
    #[arg(short, long, default_value = DEFAULT_CONFIG_PATH)]
    config: PathBuf,
}

impl Default for ServeArgs {
    fn default() -> Self {
        Self {
            config: PathBuf::from(DEFAULT_CONFIG_PATH),
        }
    }
}

impl ServeArgs {
    pub async fn run(self) -> Result<()> {
        init_tracing();
        let config = Config::load(&self.config)?;
        server::run(config).await
    }
}

/// Initializes the tracing subscriber for structured logging.
///
/// Uses `RUST_LOG` environment variable if set, otherwise defaults to `info` level.
fn init_tracing() {
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .with(fmt::layer())
        .init();
}
