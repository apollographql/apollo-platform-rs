//! Configuration types for the health probe service.

use apollo_configuration::configuration;
use apollo_configuration::types::Duration;

/// URL paths at which the three probe endpoints are served.
#[configuration]
pub struct ProbePathsConfig {
    /// Path for the liveness probe. Defaults to `/health/live`.
    #[config(default = "/health/live".to_string())]
    pub liveness: String,
    /// Path for the readiness probe. Defaults to `/health/ready`.
    #[config(default = "/health/ready".to_string())]
    pub readiness: String,
    /// Path for the startup probe. Defaults to `/health/startup`.
    #[config(default = "/health/startup".to_string())]
    pub startup: String,
}

/// Configuration for the health probe service.
///
/// Parse from YAML using [`apollo_configuration::parse_yaml`].
///
/// # Example
///
/// ```yaml
/// recovery_ttl: 30s
/// paths:
///   liveness:  /health/live
///   readiness: /health/ready
///   startup:   /health/startup
/// ```
#[configuration]
pub struct HealthEndpointsConfig {
    /// How long a readiness indicator stays unhealthy before auto-recovering.
    ///
    /// Accepts human-readable durations: `30s`, `5m`, `1h30m`. Defaults to `30s`.
    ///
    /// The builder applies this value automatically when you call
    /// [`HealthEndpointsBuilder::readiness`](crate::service::HealthEndpointsBuilder::readiness).
    #[config(default = "30s".parse().unwrap())]
    pub recovery_ttl: Duration,
    /// URL paths at which the probe endpoints are served.
    pub paths: ProbePathsConfig,
}
