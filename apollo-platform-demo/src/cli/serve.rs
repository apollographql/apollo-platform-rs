//! Server startup command.

use std::path::PathBuf;

use apollo_opentelemetry::Telemetry;
use clap::Args;
use miette::Result;

use crate::config::Config;
use crate::server;

const DEFAULT_CONFIG_PATH: &str = "config.yaml";

#[derive(Args)]
pub(crate) struct ServeArgs {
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
        let config = Config::load(&self.config)?;
        // Telemetry must remain until the server has shut down
        let telemetry = Telemetry::new(config.telemetry.clone())?; // @readme:telemetry
        log::info!(
            "loaded configuration, jwt_secret={}",
            config.auth.jwt_secret
        );
        server::run(config, &telemetry).await

    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_path() {
        let args = ServeArgs::default();
        assert_eq!(args.config, PathBuf::from("config.yaml"));
    }

    #[test]
    fn custom_config_path() {
        let args = ServeArgs {
            config: PathBuf::from("/custom/path.yaml"),
        };
        assert_eq!(args.config, PathBuf::from("/custom/path.yaml"));
    }
}
