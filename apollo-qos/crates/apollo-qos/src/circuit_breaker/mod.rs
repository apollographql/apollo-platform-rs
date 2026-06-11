use apollo_configuration::ErrorCollector;
use apollo_configuration::configuration;
use apollo_configuration::types::Duration;
use std::num::NonZeroU32;

/// Configuration for circuit breaking.
///
/// Controls when the circuit trips open, how long it stays open, and how many consecutive
/// failures trigger an immediate trip regardless of the overall failure rate.
///
/// All fields have sensible defaults, so an empty config is valid.
///
/// # Example
/// ```yaml
/// failure_rate_threshold: 0.5
/// min_requests: 10
/// open_duration: 30s
/// consecutive_failures: 5
/// ```
#[allow(dead_code)]
#[configuration]
pub(crate) struct CircuitBreakerConfig {
    /// Fraction of requests that must fail before the circuit opens.
    ///
    /// Evaluated only once the window holds at least `min_requests`. Must be in the range
    /// (0.0, 1.0]: a value of `1.0` trips on 100% failure; a value of `0.5` trips on 50%.
    #[config(default = 0.5, validate = validate_failure_rate_threshold)]
    pub(crate) failure_rate_threshold: f64,

    /// Minimum requests in the sliding window before the failure rate is evaluated.
    ///
    /// Prevents the circuit from tripping on a handful of early failures. Must be ≥ 1.
    /// Defaults to `10`.
    #[config(default = NonZeroU32::new(10).unwrap())]
    pub(crate) min_requests: NonZeroU32,

    /// How long the circuit stays open before allowing a single probe request through.
    ///
    /// Must be greater than zero. Defaults to `30s`.
    #[config(
        default = Duration::from(std::time::Duration::from_secs(30)),
        validate = validate_open_duration
    )]
    pub(crate) open_duration: Duration,

    /// Number of consecutive failures that immediately trip the circuit.
    ///
    /// Trips the circuit before a full rate window fills — useful for catching hard failures
    /// fast. Must be ≥ 1. Defaults to `5`.
    #[config(default = NonZeroU32::new(5).unwrap())]
    pub(crate) consecutive_failures: NonZeroU32,
}

fn validate_failure_rate_threshold(value: &f64, mut errors: ErrorCollector) {
    if *value <= 0.0 || *value > 1.0 {
        errors.report_simple("failure_rate_threshold must be greater than 0.0 and at most 1.0");
    }
}

fn validate_open_duration(duration: &Duration, mut errors: ErrorCollector) {
    if duration.is_zero() {
        errors.report_simple("open_duration must be greater than zero");
    }
}

#[cfg(test)]
mod tests {
    use super::CircuitBreakerConfig;
    use apollo_configuration::ParseYamlOptions;
    use indoc::indoc;
    use std::time::Duration;

    fn parse(yaml: &str) -> Result<CircuitBreakerConfig, apollo_configuration::ConfigError> {
        apollo_configuration::parse_yaml(yaml, &ParseYamlOptions::default())
    }

    #[test]
    fn defaults_are_applied_when_config_is_empty() {
        let config = parse("{}").expect("empty config should be valid");
        assert_eq!(config.failure_rate_threshold, 0.5);
        assert_eq!(config.min_requests.get(), 10);
        assert_eq!(*config.open_duration, Duration::from_secs(30));
        assert_eq!(config.consecutive_failures.get(), 5);
    }

    #[test]
    fn valid_full_config_parses() {
        let config = parse(indoc! {r#"
            failure_rate_threshold: 0.8
            min_requests: 20
            open_duration: 1m
            consecutive_failures: 3
        "#})
        .expect("valid config should parse");
        assert_eq!(config.failure_rate_threshold, 0.8);
        assert_eq!(config.min_requests.get(), 20);
        assert_eq!(*config.open_duration, Duration::from_secs(60));
        assert_eq!(config.consecutive_failures.get(), 3);
    }

    #[test]
    fn failure_rate_threshold_at_upper_bound_is_valid() {
        parse(indoc! {r#"
            failure_rate_threshold: 1.0
        "#})
        .expect("threshold of 1.0 should be valid");
    }

    #[test]
    fn failure_rate_threshold_of_zero_is_rejected() {
        parse(indoc! {r#"
            failure_rate_threshold: 0.0
        "#})
        .expect_err("threshold of 0.0 should be rejected");
    }

    #[test]
    fn failure_rate_threshold_above_one_is_rejected() {
        parse(indoc! {r#"
            failure_rate_threshold: 1.1
        "#})
        .expect_err("threshold above 1.0 should be rejected");
    }

    #[test]
    fn min_requests_of_zero_is_rejected() {
        parse(indoc! {r#"
            min_requests: 0
        "#})
        .expect_err("min_requests of 0 should be rejected");
    }

    #[test]
    fn open_duration_of_zero_is_rejected() {
        parse(indoc! {r#"
            open_duration: 0s
        "#})
        .expect_err("open_duration of 0s should be rejected");
    }

    #[test]
    fn consecutive_failures_of_zero_is_rejected() {
        parse(indoc! {r#"
            consecutive_failures: 0
        "#})
        .expect_err("consecutive_failures of 0 should be rejected");
    }
}
