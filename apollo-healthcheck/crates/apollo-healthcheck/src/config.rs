//! Configuration types for the health probe service.

use apollo_configuration::configuration;
use apollo_configuration::types::Duration;

fn default_liveness_path() -> String {
    "/health/live".to_string()
}

fn default_readiness_path() -> String {
    "/health/ready".to_string()
}

fn default_startup_path() -> String {
    "/health/startup".to_string()
}

fn default_recovery_ttl() -> Duration {
    "30s".parse().expect("30s is a valid duration")
}

/// URL paths at which the three probe endpoints are served.
#[configuration]
#[derive(PartialEq, Eq)]
pub struct ProbePathsConfig {
    /// Path for the liveness probe. Defaults to `/health/live`.
    #[config(default = default_liveness_path())]
    pub liveness: String,
    /// Path for the readiness probe. Defaults to `/health/ready`.
    #[config(default = default_readiness_path())]
    pub readiness: String,
    /// Path for the startup probe. Defaults to `/health/startup`.
    #[config(default = default_startup_path())]
    pub startup: String,
}

/// Configuration for the health probe service.
///
/// Parse from a `healthcheck:` YAML block using [`apollo_configuration::parse_yaml`].
///
/// # Example
///
/// ```yaml
/// healthcheck:
///   recovery_ttl: 30s
///   paths:
///     liveness:  /health/live
///     readiness: /health/ready
///     startup:   /health/startup
/// ```
#[configuration]
#[derive(PartialEq, Eq)]
pub struct HealthServiceConfig {
    /// How long a readiness indicator stays unhealthy before auto-recovering.
    ///
    /// Accepts human-readable durations: `30s`, `5m`, `1h30m`. Defaults to `30s`.
    #[config(default = default_recovery_ttl())]
    pub recovery_ttl: Duration,
    /// URL paths at which the probe endpoints are served.
    pub paths: ProbePathsConfig,
}
