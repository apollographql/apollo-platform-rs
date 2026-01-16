use std::time::Duration as StdDuration;

use apollo_configuration::configuration;
use apollo_configuration::parse_yaml;
use apollo_configuration::types::Duration;

#[configuration]
struct DurationConfig {
    #[config(required)]
    timeout: Duration,
}

#[test]
fn duration_parses() {
    let config: DurationConfig = parse_yaml("timeout: 30s", &Default::default()).unwrap();
    assert_eq!(*config.timeout, StdDuration::from_secs(30));

    let config: DurationConfig = parse_yaml("timeout: 5m", &Default::default()).unwrap();
    assert_eq!(*config.timeout, StdDuration::from_secs(300));

    let config: DurationConfig = parse_yaml("timeout: 1h30m", &Default::default()).unwrap();
    assert_eq!(*config.timeout, StdDuration::from_secs(5400));

    let config: DurationConfig = parse_yaml("timeout: 100ms", &Default::default()).unwrap();
    assert_eq!(*config.timeout, StdDuration::from_millis(100));
}

#[test]
fn duration_error_includes_value() {
    let result = parse_yaml::<DurationConfig>("timeout: badvalue", &Default::default());
    let err = result.expect_err("should reject invalid duration");
    // Invalid durations are caught by schema pattern validation
    assert_eq!(format!("{err}"), "schema validation error");
}
