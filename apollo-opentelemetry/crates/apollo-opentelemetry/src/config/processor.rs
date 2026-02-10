//! Batch and rate-limited processor configuration traits.
//!
//! Provides shared logic for batch processors including effective value
//! calculations and conversions to SDK BatchConfig types.

use std::time::Duration;

use apollo_configuration::ErrorCollector;
use apollo_errors::Error;
use miette::Diagnostic;

/// Rate-limited processor configuration errors.
#[derive(Debug, Error, Diagnostic)]
pub enum RateLimitProcessorConfigError {
    /// The configured max_rate would require more concurrent exports than allowed.
    #[error(
        "max_rate of {max_rate}/s would require {required_concurrent} concurrent exports, \
         exceeding the limit of {limit}"
    )]
    #[diagnostic(
        code(telemetry::rate_limited_processor::configured_concurrent_exports_limit_exceeded),
        help(
            "Either:\n  \
             - decrease max_rate to at most {max_achievable_rate}/s, or\n  \
             - increase max_export_batch_size, or\n  \
             - decrease schedule_delay, or\n  \
             - explicitly set max_concurrent_exports if you need more concurrency"
        )
    )]
    ConcurrentExportsLimitExceeded {
        #[extension]
        max_rate: u32,
        #[extension]
        required_concurrent: u32,
        #[extension]
        limit: u32,
        #[extension]
        max_achievable_rate: u32,
    },

    /// The batch processor throughput is insufficient for the configured max_rate.
    #[error("batch processor throughput ({throughput}/s) is less than max_rate ({max_rate}/s)")]
    #[diagnostic(code(telemetry::rate_limited_processor::configured_throughput_insufficient))]
    ThroughputInsufficient {
        #[extension]
        throughput: u32,
        #[extension]
        max_rate: u32,
        #[help]
        help: String,
    },
}

/// Default schedule delay in milliseconds (SDK default).
pub(crate) const DEFAULT_SCHEDULE_DELAY: u64 = 5000;

/// Default export timeout in milliseconds (SDK default).
pub(crate) const DEFAULT_EXPORT_TIMEOUT: u64 = 30000;

/// Default max export batch size (SDK default).
pub(crate) const DEFAULT_MAX_EXPORT_BATCH_SIZE: u32 = 512;

/// Default max queue size (SDK default).
pub(crate) const DEFAULT_MAX_QUEUE_SIZE: u32 = 2048;

/// Maximum allowed concurrent exports to prevent resource exhaustion.
pub(crate) const MAX_CONCURRENT_EXPORTS_LIMIT: u32 = 16;

/// Trait for batch processor configurations.
///
/// Provides default implementations for calculating effective values based
/// on the raw configuration values.
pub(crate) trait BatchProcessorConfig {
    fn schedule_delay(&self) -> Option<u64>;
    fn export_timeout(&self) -> Option<u64>;
    fn max_export_batch_size(&self) -> Option<u32>;
    fn max_queue_size(&self) -> Option<u32>;
    fn max_concurrent_exports(&self) -> Option<u32>;

    fn effective_schedule_delay(&self) -> u64 {
        self.schedule_delay().unwrap_or(DEFAULT_SCHEDULE_DELAY)
    }

    fn effective_export_timeout(&self) -> u64 {
        self.export_timeout().unwrap_or(DEFAULT_EXPORT_TIMEOUT)
    }

    fn effective_max_export_batch_size(&self) -> u32 {
        self.max_export_batch_size()
            .unwrap_or(DEFAULT_MAX_EXPORT_BATCH_SIZE)
    }

    fn effective_max_queue_size(&self) -> u32 {
        self.max_queue_size().unwrap_or(DEFAULT_MAX_QUEUE_SIZE)
    }

    fn effective_max_concurrent_exports(&self) -> u32 {
        self.max_concurrent_exports().unwrap_or(1)
    }

    fn exports_per_second(&self) -> f64 {
        1000.0 / self.effective_schedule_delay() as f64
    }

    fn to_logs_batch_config(&self) -> opentelemetry_sdk::logs::BatchConfig {
        opentelemetry_sdk::logs::BatchConfigBuilder::default()
            .with_max_queue_size(self.effective_max_queue_size() as usize)
            .with_max_export_batch_size(self.effective_max_export_batch_size() as usize)
            .with_scheduled_delay(Duration::from_millis(self.effective_schedule_delay()))
            .build()
    }

    fn to_trace_batch_config(&self) -> opentelemetry_sdk::trace::BatchConfig {
        opentelemetry_sdk::trace::BatchConfigBuilder::default()
            .with_max_queue_size(self.effective_max_queue_size() as usize)
            .with_max_export_batch_size(self.effective_max_export_batch_size() as usize)
            .with_scheduled_delay(Duration::from_millis(self.effective_schedule_delay()))
            .build()
    }
}

/// Trait for rate-limited processor configurations.
///
/// Extends `BatchProcessorConfig` with rate limiting and throughput calculations.
pub(crate) trait RateLimitedProcessorConfig: BatchProcessorConfig {
    fn max_rate(&self) -> u32;

    fn max_throughput(&self) -> f64 {
        self.exports_per_second()
            * self.effective_max_export_batch_size() as f64
            * self.effective_max_concurrent_exports() as f64
    }

    fn max_achievable_rate_at_concurrent_limit(&self) -> u32 {
        (MAX_CONCURRENT_EXPORTS_LIMIT as f64
            * self.effective_max_export_batch_size() as f64
            * self.exports_per_second())
        .floor() as u32
    }

    fn required_concurrent_exports_for_rate(&self) -> u32 {
        let schedule_delay = self.effective_schedule_delay();
        let max_export_batch_size = self.effective_max_export_batch_size();
        (self.max_rate() as u64 * schedule_delay).div_ceil(max_export_batch_size as u64 * 1000)
            as u32
    }

    fn required_schedule_delay_for_rate(&self) -> u64 {
        (1000.0
            * self.effective_max_export_batch_size() as f64
            * Self::effective_max_concurrent_exports(self) as f64
            / self.max_rate() as f64)
            .floor() as u64
    }

    fn required_batch_size_for_rate(&self) -> u32 {
        (self.max_rate() as f64
            / (self.exports_per_second() * self.effective_max_concurrent_exports() as f64))
            .ceil() as u32
    }
}

/// Validates that the batch processor can keep up with the rate limiter.
///
/// The batch processor exports `max_export_batch_size` items every `schedule_delay` ms,
/// with up to `max_concurrent_exports` concurrent export operations.
/// If this throughput is less than `max_rate`, items will back up in the queue.
///
/// Only suggests changes for parameters that weren't explicitly set by the user.
pub(crate) fn validate_rate_limited_processor<T: RateLimitedProcessorConfig>(
    config: &T,
    mut errors: ErrorCollector<'_>,
) {
    // Check if achieving max_rate would require more concurrent exports than allowed
    let required_concurrent = config.required_concurrent_exports_for_rate();
    if config.max_concurrent_exports().is_none()
        && required_concurrent > MAX_CONCURRENT_EXPORTS_LIMIT
    {
        errors.report(
            RateLimitProcessorConfigError::ConcurrentExportsLimitExceeded {
                max_rate: config.max_rate(),
                required_concurrent,
                limit: MAX_CONCURRENT_EXPORTS_LIMIT,
                max_achievable_rate: config.max_achievable_rate_at_concurrent_limit(),
            },
        );
        return;
    }

    let max_throughput = config.max_throughput();
    if max_throughput < config.max_rate() as f64 {
        let max_throughput_int = max_throughput.floor() as u32;

        // Build suggestions only for parameters that weren't explicitly set.
        // Prefer suggesting max_concurrent_exports over batch size since APMs
        // work better with smaller, more frequent batches.
        let mut suggestions = Vec::new();

        if config.max_concurrent_exports().is_none() {
            suggestions.push(format!(
                "increase max_concurrent_exports to at least {}",
                config.required_concurrent_exports_for_rate()
            ));
        }

        if config.schedule_delay().is_none() {
            suggestions.push(format!(
                "decrease schedule_delay to at most {}ms",
                config.required_schedule_delay_for_rate()
            ));
        }

        if config.max_export_batch_size().is_none() {
            suggestions.push(format!(
                "increase max_export_batch_size to at least {}",
                config.required_batch_size_for_rate()
            ));
        }

        // Always suggest reducing max_rate as a fallback
        suggestions.push(format!(
            "decrease max_rate to at most {}",
            max_throughput_int
        ));

        errors.report(RateLimitProcessorConfigError::ThroughputInsufficient {
            throughput: max_throughput_int,
            max_rate: config.max_rate(),
            help: format!(
                "To achieve max_rate of {}/s, either:\n  - {}",
                config.max_rate(),
                suggestions.join(", or\n  - ")
            ),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::OpenTelemetryConfig;
    use apollo_configuration::parse_yaml;

    /// Test config with all optional fields.
    struct TestConfig {
        max_rate: u32,
        schedule_delay: Option<u64>,
        export_timeout: Option<u64>,
        max_export_batch_size: Option<u32>,
        max_queue_size: Option<u32>,
        max_concurrent_exports: Option<u32>,
    }

    impl TestConfig {
        fn new(max_rate: u32) -> Self {
            Self {
                max_rate,
                schedule_delay: None,
                export_timeout: None,
                max_export_batch_size: None,
                max_queue_size: None,
                max_concurrent_exports: None,
            }
        }

        fn with_schedule_delay(mut self, delay: u64) -> Self {
            self.schedule_delay = Some(delay);
            self
        }

        fn with_max_export_batch_size(mut self, size: u32) -> Self {
            self.max_export_batch_size = Some(size);
            self
        }

        fn with_max_concurrent_exports(mut self, exports: u32) -> Self {
            self.max_concurrent_exports = Some(exports);
            self
        }
    }

    impl BatchProcessorConfig for TestConfig {
        fn schedule_delay(&self) -> Option<u64> {
            self.schedule_delay
        }
        fn export_timeout(&self) -> Option<u64> {
            self.export_timeout
        }
        fn max_export_batch_size(&self) -> Option<u32> {
            self.max_export_batch_size
        }
        fn max_queue_size(&self) -> Option<u32> {
            self.max_queue_size
        }
        fn max_concurrent_exports(&self) -> Option<u32> {
            self.max_concurrent_exports
        }
    }

    impl RateLimitedProcessorConfig for TestConfig {
        fn max_rate(&self) -> u32 {
            self.max_rate
        }
    }

    // Calculation tests - document the formulas

    #[test]
    fn exports_per_second_with_default_delay() {
        let config = TestConfig::new(100);
        // 1000ms / 5000ms = 0.2 exports/second
        assert!((config.exports_per_second() - 0.2).abs() < 0.001);
    }

    #[test]
    fn max_throughput_with_defaults() {
        let config = TestConfig::new(100);
        // exports_per_second (0.2) * batch_size (512) * concurrent (1) = 102.4
        assert!((config.max_throughput() - 102.4).abs() < 0.001);
    }

    #[test]
    fn required_concurrent_exports_for_rate() {
        // With defaults: schedule_delay=5000, batch_size=512
        // For max_rate=500: ceil(500 * 5000 / (512 * 1000)) = ceil(4.88) = 5
        let config = TestConfig::new(500);
        assert_eq!(config.required_concurrent_exports_for_rate(), 5);
    }

    #[test]
    #[cfg(feature = "otlp")]
    fn validation_passes_when_throughput_sufficient() {
        // max_rate=100, throughput=102.4 with defaults - should pass validation
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 100
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        );
        assert!(result.is_ok());
    }

    #[test]
    #[cfg(feature = "otlp")]
    fn validation_fails_when_throughput_insufficient() {
        // max_rate=500, throughput=102.4 with defaults - should fail validation
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 500
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        );
        let err = result.unwrap_err();
        let message = format!("{err:?}");
        // Debug format shows struct fields: ThroughputInsufficient { throughput: 102, max_rate: 500, ... }
        assert!(
            message.contains("throughput: 102"),
            "error should mention throughput: {message}"
        );
        assert!(
            message.contains("max_rate: 500"),
            "error should mention max_rate: {message}"
        );
    }

    #[test]
    #[cfg(feature = "otlp")]
    fn validation_passes_with_sufficient_concurrent_exports() {
        // max_rate=500, with 5 concurrent exports = 512 throughput
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 500
                        max_concurrent_exports: 5
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        );
        assert!(result.is_ok());
    }

    #[test]
    #[cfg(feature = "otlp")]
    fn validation_passes_with_faster_schedule_delay() {
        // max_rate=500, with 1000ms delay = 512 throughput
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 500
                        schedule_delay: 1000
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        );
        assert!(result.is_ok());
    }

    #[test]
    #[cfg(feature = "otlp")]
    fn validation_passes_with_larger_batch_size_yaml() {
        // max_rate=500, with 2500 batch size = 500 throughput
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 500
                        max_export_batch_size: 2500
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        );
        assert!(result.is_ok());
    }

    #[test]
    #[cfg(feature = "otlp")]
    fn validation_error_suggests_concurrent_exports() {
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 500
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        );
        let err = result.unwrap_err();
        let message = format!("{err:?}");
        assert!(
            message.contains("max_concurrent_exports"),
            "error should suggest max_concurrent_exports"
        );
    }

    #[test]
    #[cfg(feature = "otlp")]
    fn validation_error_omits_suggestion_for_explicit_value() {
        // All batch params explicitly set, so only max_rate suggestion should appear
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 500
                        schedule_delay: 5000
                        max_export_batch_size: 512
                        max_concurrent_exports: 1
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        );
        let err = result.unwrap_err();
        let message = format!("{err:?}");
        assert!(
            message.contains("decrease max_rate"),
            "error should suggest decreasing max_rate"
        );
        // Check that other suggestions are NOT present since values were explicit
        assert!(
            !message.contains("increase max_concurrent_exports"),
            "should not suggest max_concurrent_exports when explicitly set"
        );
    }

    #[test]
    #[cfg(feature = "otlp")]
    fn validation_fails_when_rate_exceeds_concurrent_exports_limit() {
        // max_rate=2000 with defaults would need ~20 concurrent exports,
        // exceeding the limit of 16. Max achievable is 16*512*0.2 = 1638/s
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 2000
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        );
        let err = result.unwrap_err();
        let message = format!("{err:?}");
        // Debug format shows struct fields: ConcurrentExportsLimitExceeded { limit: 16, max_achievable_rate: 1638, ... }
        assert!(
            message.contains("limit: 16"),
            "error should mention concurrent exports limit: {message}"
        );
        assert!(
            message.contains("max_achievable_rate: 1638"),
            "error should include max achievable rate: {message}"
        );
    }
}
