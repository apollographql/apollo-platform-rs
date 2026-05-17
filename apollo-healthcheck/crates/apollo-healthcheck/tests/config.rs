mod common;

use std::time::Duration as StdDuration;

use apollo_configuration::{ConfigError, parse_yaml};
use apollo_healthcheck::config::HealthEndpointsConfig;
use indoc::indoc;

// --- recovery_ttl ---

#[test]
fn recovery_ttl_defaults_to_30s() {
    let config: HealthEndpointsConfig = parse_yaml("{}", &Default::default()).unwrap();
    assert_eq!(*config.recovery_ttl, StdDuration::from_secs(30));
}

#[test]
fn recovery_ttl_parses_explicit_value() {
    let config: HealthEndpointsConfig = parse_yaml(
        indoc! {"
            recovery_ttl: 60s
        "},
        &Default::default(),
    )
    .unwrap();
    assert_eq!(*config.recovery_ttl, StdDuration::from_secs(60));
}

// --- probe paths ---

#[test]
fn paths_default_to_health_endpoints() {
    let config: HealthEndpointsConfig = parse_yaml("{}", &Default::default()).unwrap();
    assert_eq!(config.paths.liveness, "/health/live");
    assert_eq!(config.paths.readiness, "/health/ready");
    assert_eq!(config.paths.startup, "/health/startup");
}

#[test]
fn paths_parse_custom_values() {
    let config: HealthEndpointsConfig = parse_yaml(
        indoc! {"
            paths:
              liveness:  /healthz/live
              readiness: /healthz/ready
              startup:   /healthz/startup
        "},
        &Default::default(),
    )
    .unwrap();
    assert_eq!(config.paths.liveness, "/healthz/live");
    assert_eq!(config.paths.readiness, "/healthz/ready");
    assert_eq!(config.paths.startup, "/healthz/startup");
}

// --- env-var substitution ---

#[test]
fn env_var_substitution_uses_set_variable() -> Result<(), Box<dyn std::error::Error>> {
    let config = common::parse_config_with_vars(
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
    let config = common::parse_config_with_vars(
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
    let err = common::parse_config_with_vars(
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
