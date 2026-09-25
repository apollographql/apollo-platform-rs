//! Configuration types for the health probe service.

use apollo_configuration::configuration;
use apollo_configuration::types::Duration;

/// URL paths at which the three probe endpoints are served.
#[configuration]
pub struct ProbePathsConfig {
    /// Path for the liveness probe. Defaults to `/health/live`.
    #[config(default = "/health/live".to_string())]
    pub(crate) liveness: String,
    /// Path for the readiness probe. Defaults to `/health/ready`.
    #[config(default = "/health/ready".to_string())]
    pub(crate) readiness: String,
    /// Path for the startup probe. Defaults to `/health/startup`.
    #[config(default = "/health/startup".to_string())]
    pub(crate) startup: String,
}

/// Configuration for the health probe service.
///
/// Parse from YAML using [`apollo_configuration::ConfigParser`].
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
    /// Accepts human-readable durations: `30s`, `5m`, `1h30m`. Defaults to `30s`.
    /// Each new unhealthy signal resets the window.
    #[config(default = "30s".parse().unwrap())]
    pub(crate) recovery_ttl: Duration,
    /// URL paths at which the probe endpoints are served.
    pub(crate) paths: ProbePathsConfig,
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::time::Duration as StdDuration;

    use apollo_configuration::{ConfigError, ConfigParser, expansion::MapVariables};
    use indoc::indoc;

    use super::HealthEndpointsConfig;

    fn parse_with_vars(
        yaml: &str,
        vars: &[(&str, &str)],
    ) -> Result<HealthEndpointsConfig, ConfigError> {
        let map = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect::<HashMap<_, _>>();
        ConfigParser::builder()
            .add_variables(MapVariables(map))
            .build()
            .unwrap()
            .parse_yaml(yaml)
    }

    // --- recovery_ttl ---

    #[test]
    fn recovery_ttl_defaults_to_30s() {
        let config: HealthEndpointsConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml("{}")
            .unwrap();
        assert_eq!(*config.recovery_ttl, StdDuration::from_secs(30));
    }

    #[test]
    fn recovery_ttl_parses_explicit_value() {
        let config: HealthEndpointsConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc! {"
                recovery_ttl: 60s
            "})
            .unwrap();
        assert_eq!(*config.recovery_ttl, StdDuration::from_secs(60));
    }

    // --- probe paths ---

    #[test]
    fn paths_default_to_health_endpoints() {
        let config: HealthEndpointsConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml("{}")
            .unwrap();
        assert_eq!(config.paths.liveness, "/health/live");
        assert_eq!(config.paths.readiness, "/health/ready");
        assert_eq!(config.paths.startup, "/health/startup");
    }

    #[test]
    fn paths_parse_custom_values() {
        let config: HealthEndpointsConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc! {"
                paths:
                  liveness:  /healthz/live
                  readiness: /healthz/ready
                  startup:   /healthz/startup
            "})
            .unwrap();
        assert_eq!(config.paths.liveness, "/healthz/live");
        assert_eq!(config.paths.readiness, "/healthz/ready");
        assert_eq!(config.paths.startup, "/healthz/startup");
    }

    // --- env-var substitution ---

    #[test]
    fn env_var_substitution_uses_set_variable() -> Result<(), Box<dyn std::error::Error>> {
        let config = parse_with_vars(
            indoc! {"
                recovery_ttl: ${env.HEALTH_TTL}
            "},
            &[("HEALTH_TTL", "2m")],
        )?;
        assert_eq!(*config.recovery_ttl, StdDuration::from_secs(120));
        Ok(())
    }

    #[test]
    fn env_var_absent_with_fallback_uses_fallback() -> Result<(), Box<dyn std::error::Error>> {
        let config = parse_with_vars(
            indoc! {"
                recovery_ttl: ${env.HEALTH_TTL:-1m}
            "},
            &[],
        )?;
        assert_eq!(*config.recovery_ttl, StdDuration::from_secs(60));
        Ok(())
    }

    #[test]
    fn env_var_absent_errors() {
        let err = parse_with_vars(
            indoc! {"
                recovery_ttl: ${env.HEALTH_TTL}
            "},
            &[],
        )
        .unwrap_err();
        assert!(
            matches!(err, ConfigError::ExpansionError(_)),
            "expected an expansion error, got: {err:?}"
        );
    }
}
