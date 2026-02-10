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
    /// The configured max_rate would require a batch size larger than allowed.
    #[error(
        "max_rate of {max_rate}/s would require batch size of {required_batch_size}, \
         exceeding the limit of {limit}"
    )]
    #[diagnostic(
        code(telemetry::rate_limited_processor::batch_size_limit_exceeded),
        help(
            "Either:\n  \
             - decrease max_rate to at most {max_achievable_rate}/s, or\n  \
             - decrease schedule_delay to export more frequently, or\n  \
             - explicitly set max_export_batch_size if your APM supports larger batches"
        )
    )]
    BatchSizeLimitExceeded {
        max_rate: u32,
        required_batch_size: u32,
        limit: u32,
        max_achievable_rate: u32,
    },

    /// The batch processor throughput is insufficient for the configured max_rate.
    #[error("batch processor throughput ({throughput}/s) is less than max_rate ({max_rate}/s)")]
    #[diagnostic(code(telemetry::rate_limited_processor::configured_throughput_insufficient))]
    ThroughputInsufficient {
        throughput: u32,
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

/// Maximum allowed batch size to prevent APM rejections.
///
/// Many APMs have limits on batch sizes (typically 5000-10000 items or 5MB).
/// This limit prevents auto-computed batch sizes from exceeding what most APMs accept.
pub(crate) const MAX_BATCH_SIZE_LIMIT: u32 = 8192;

/// Trait for batch processor configurations.
///
/// Provides default implementations for calculating effective values based
/// on the raw configuration values.
pub(crate) trait BatchProcessorConfig {
    fn schedule_delay(&self) -> Option<u64>;
    fn export_timeout(&self) -> Option<u64>;
    fn max_export_batch_size(&self) -> Option<u32>;
    fn max_queue_size(&self) -> Option<u32>;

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

    fn exports_per_second(&self) -> f64 {
        1000.0 / self.effective_schedule_delay() as f64
    }
}

/// Trait for rate-limited processor configurations.
///
/// Extends `BatchProcessorConfig` with rate limiting and throughput calculations.
pub(crate) trait RateLimitedProcessorConfig: BatchProcessorConfig {
    fn max_rate(&self) -> u32;

    fn max_throughput(&self) -> f64 {
        self.exports_per_second() * self.effective_max_export_batch_size() as f64
    }

    fn required_batch_size_for_rate(&self) -> u32 {
        (self.max_rate() as f64 / self.exports_per_second()).ceil() as u32
    }

    fn max_achievable_rate_at_batch_limit(&self) -> u32 {
        (MAX_BATCH_SIZE_LIMIT as f64 * self.exports_per_second()).floor() as u32
    }

    /// Returns the batch size to use: the user's explicit value if set, otherwise computed.
    fn effective_batch_size_for_rate(&self) -> u32 {
        self.max_export_batch_size()
            .unwrap_or_else(|| self.required_batch_size_for_rate())
    }

    fn to_logs_batch_config(&self) -> opentelemetry_sdk::logs::BatchConfig {
        opentelemetry_sdk::logs::BatchConfigBuilder::default()
            .with_max_queue_size(self.effective_max_queue_size() as usize)
            .with_max_export_batch_size(self.effective_batch_size_for_rate() as usize)
            .with_scheduled_delay(Duration::from_millis(self.effective_schedule_delay()))
            .build()
    }

    fn to_trace_batch_config(&self) -> opentelemetry_sdk::trace::BatchConfig {
        opentelemetry_sdk::trace::BatchConfigBuilder::default()
            .with_max_queue_size(self.effective_max_queue_size() as usize)
            .with_max_export_batch_size(self.effective_batch_size_for_rate() as usize)
            .with_scheduled_delay(Duration::from_millis(self.effective_schedule_delay()))
            .build()
    }
}

/// Validates that the batch processor can keep up with the rate limiter.
///
/// The batch processor exports `max_export_batch_size` items every `schedule_delay` ms.
/// If this throughput is less than `max_rate`, items will back up in the queue.
///
/// When `max_export_batch_size` is not explicitly set, it is auto-computed to achieve
/// `max_rate`. However, validation fails if the required batch size would exceed
/// `MAX_BATCH_SIZE_LIMIT`, as many APMs reject very large batches.
///
/// When `max_export_batch_size` is explicitly set, validation fails if throughput
/// is insufficient for the configured `max_rate`.
pub(crate) fn validate_rate_limited_processor<T: RateLimitedProcessorConfig>(
    config: &T,
    mut errors: ErrorCollector<'_>,
) {
    // Check if achieving max_rate would require a batch size larger than allowed
    let required_batch_size = config.required_batch_size_for_rate();
    if config.max_export_batch_size().is_none() && required_batch_size > MAX_BATCH_SIZE_LIMIT {
        errors.report(RateLimitProcessorConfigError::BatchSizeLimitExceeded {
            max_rate: config.max_rate(),
            required_batch_size,
            limit: MAX_BATCH_SIZE_LIMIT,
            max_achievable_rate: config.max_achievable_rate_at_batch_limit(),
        });
        return;
    }

    // If batch_size is not explicitly set, it will be auto-computed (within limits)
    if config.max_export_batch_size().is_none() {
        return;
    }

    // batch_size is explicitly set - check if throughput is sufficient
    let max_throughput = config.max_throughput();
    if max_throughput < config.max_rate() as f64 {
        let max_throughput_int = max_throughput.floor() as u32;

        errors.report(RateLimitProcessorConfigError::ThroughputInsufficient {
            throughput: max_throughput_int,
            max_rate: config.max_rate(),
            help: format!(
                "To achieve max_rate of {}/s, decrease max_rate to at most {}",
                config.max_rate(),
                max_throughput_int
            ),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test config with all optional fields.
    struct TestConfig {
        max_rate: u32,
        schedule_delay: Option<u64>,
        export_timeout: Option<u64>,
        max_export_batch_size: Option<u32>,
        max_queue_size: Option<u32>,
    }

    impl TestConfig {
        fn new(max_rate: u32) -> Self {
            Self {
                max_rate,
                schedule_delay: None,
                export_timeout: None,
                max_export_batch_size: None,
                max_queue_size: None,
            }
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
    }

    impl RateLimitedProcessorConfig for TestConfig {
        fn max_rate(&self) -> u32 {
            self.max_rate
        }
    }

    #[test]
    fn exports_per_second_with_default_delay() {
        let config = TestConfig::new(100);
        // 1000ms / 5000ms = 0.2 exports/second
        assert!((config.exports_per_second() - 0.2).abs() < 0.001);
    }

    #[test]
    fn max_throughput_with_defaults() {
        let config = TestConfig::new(100);
        // exports_per_second (0.2) * batch_size (512) = 102.4
        assert!((config.max_throughput() - 102.4).abs() < 0.001);
    }

    #[test]
    fn required_batch_size_for_rate() {
        // With defaults: schedule_delay=5000 (0.2 exports/s)
        // For max_rate=500: ceil(500 / 0.2) = 2500
        let config = TestConfig::new(500);
        assert_eq!(config.required_batch_size_for_rate(), 2500);
    }
}

#[cfg(test)]
mod test {
    use crate::OpenTelemetryConfig;
    use apollo_configuration::parse_yaml;

    #[test]
    fn rate_limited_span_processor_auto_computes_batch_size() {
        // When only max_rate is set, max_export_batch_size is computed to achieve it.
        // max_rate=500 with default schedule_delay=5000ms:
        // exports_per_second = 1000/5000 = 0.2
        // required_batch_size = ceil(500 / 0.2) = 2500
        let _config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
            tracer_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 500
        "},
            &Default::default(),
        )
        .unwrap();
    }

    #[test]
    fn rate_limited_span_processor_invalid_explicit_batch_size_insufficient() {
        // When user explicitly sets batch_size too low, validation fails.
        // max_rate=500, schedule_delay=5000ms (default), batch_size=100 = 20/s throughput
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
            tracer_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 500
                    max_export_batch_size: 100
        "},
            &Default::default(),
        );

        assert!(result.is_err());
        let err = format!("{:?}", result.unwrap_err());
        assert!(
            err.contains("ThroughputInsufficient"),
            "should report throughput insufficient error: {err}"
        );
        // should suggest decreasing max_rate
        assert!(
            err.contains("decrease max_rate"),
            "should suggest decreasing max_rate: {err}"
        );
    }

    #[test]
    fn rate_limited_span_processor_valid_with_explicit_batch_size() {
        // User can explicitly set batch_size if it's sufficient.
        // batch_size=2500 / 5000ms = 500/s throughput >= 500/s
        let _config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
            tracer_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 500
                    max_export_batch_size: 2500
        "},
            &Default::default(),
        )
        .unwrap();
    }

    #[test]
    fn rate_limited_log_processor_auto_computes_batch_size() {
        // When only max_rate is set, batch_size is computed to achieve it.
        let _config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
            logger_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 500
        "},
            &Default::default(),
        )
        .unwrap();
    }

    #[test]
    fn rate_limited_log_processor_invalid_explicit_batch_size_insufficient() {
        // When user explicitly sets batch_size too low, validation fails.
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
            logger_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 500
                    max_export_batch_size: 100
        "},
            &Default::default(),
        );

        assert!(result.is_err());
        let err = format!("{:?}", result.unwrap_err());
        assert!(
            err.contains("ThroughputInsufficient"),
            "should report throughput insufficient error: {err}"
        );
        // should suggest decreasing max_rate
        assert!(
            err.contains("decrease max_rate"),
            "should suggest decreasing max_rate: {err}"
        );
    }

    #[test]
    fn rate_limited_log_processor_valid_with_explicit_batch_size() {
        // User can explicitly set batch_size if it's sufficient.
        let _config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
            logger_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 500
                    max_export_batch_size: 2500
        "},
            &Default::default(),
        )
        .unwrap();
    }

    #[test]
    fn rate_limited_span_processor_auto_computes_within_limit() {
        // When batch_size is not set, it's auto-computed, so validation passes
        // as long as the required batch size is within the limit.
        // max_rate=1000 with schedule_delay=5000ms needs batch_size=5000 (within 8192 limit)
        let _config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
            tracer_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 1000
                    schedule_delay: 5000
        "},
            &Default::default(),
        )
        .unwrap();
    }

    #[test]
    fn rate_limited_span_processor_rejects_rate_exceeding_batch_limit() {
        // max_rate=10000 with schedule_delay=5000ms would need batch_size=50000,
        // exceeding the limit of 8192. Max achievable is 8192 * 0.2 = 1638/s.
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
            tracer_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 10000
        "},
            &Default::default(),
        );

        assert!(result.is_err());
        let err = format!("{:?}", result.unwrap_err());
        assert!(
            err.contains("BatchSizeLimitExceeded"),
            "should report batch size limit exceeded: {err}"
        );
        assert!(
            err.contains("limit: 8192"),
            "should mention the batch size limit: {err}"
        );
    }

    #[test]
    fn rate_limited_span_processor_allows_explicit_high_batch_size() {
        // User can explicitly set a high batch size if their APM supports it.
        // max_rate=10000 with batch_size=50000 and schedule_delay=5000ms = 10000/s throughput
        let _config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
            tracer_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 10000
                    max_export_batch_size: 50000
        "},
            &Default::default(),
        )
        .unwrap();
    }

    #[test]
    fn rate_limited_log_processor_rejects_rate_exceeding_batch_limit() {
        // Same test for logs
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
            logger_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 10000
        "},
            &Default::default(),
        );

        assert!(result.is_err());
        let err = format!("{:?}", result.unwrap_err());
        assert!(
            err.contains("BatchSizeLimitExceeded"),
            "should report batch size limit exceeded: {err}"
        );
    }
}
