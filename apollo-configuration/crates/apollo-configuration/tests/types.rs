//! Tests for configuration value types.

use apollo_configuration::configuration;
use apollo_configuration::parse_yaml;
use std::time::Duration;

#[configuration]
struct DurationConfig {
    #[config(required)]
    timeout: Duration,
}

#[test]
fn duration_parses() {
    let config: DurationConfig = parse_yaml("timeout: 30s", &Default::default()).unwrap();
    assert_eq!(config.timeout, Duration::from_secs(30));

    let config: DurationConfig = parse_yaml("timeout: 5m", &Default::default()).unwrap();
    assert_eq!(config.timeout, Duration::from_secs(300));

    let config: DurationConfig = parse_yaml("timeout: 1h30m", &Default::default()).unwrap();
    assert_eq!(config.timeout, Duration::from_secs(5400));

    let config: DurationConfig = parse_yaml("timeout: 100ms", &Default::default()).unwrap();
    assert_eq!(config.timeout, Duration::from_millis(100));
}

#[test]
fn duration_rejects_invalid() {
    parse_yaml::<DurationConfig>("timeout: not-a-duration", &Default::default())
        .expect_err("should reject invalid duration");
}
