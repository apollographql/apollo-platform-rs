//! Rate-limited log processor.
//!
//! Provides cost protection by limiting the number of logs processed per second.
//! Logs exceeding the rate limit are dropped with periodic logging to avoid spam.

use std::fmt::Debug;
use std::sync::Arc;
use std::time::Duration;

use opentelemetry::InstrumentationScope;
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::logs::{
    BatchConfig, BatchConfigBuilder, BatchLogProcessor, LogExporter, LogProcessor, SdkLogRecord,
};

use super::super::RateLimiter;
use crate::config::{BatchLogProcessorConfig, RateLimitedLogProcessorConfig};

/// A log processor that applies rate limiting before delegating to the inner processor.
///
/// Logs exceeding the configured rate limit are dropped with periodic logging
/// to avoid log spam. This provides cost protection against runaway telemetry
/// from misconfiguration (e.g., infinite loops) or unexpected load.
///
/// The rate limiter wraps the batch processor, dropping logs before they
/// consume queue space. This is more efficient than rate limiting at the
/// exporter level because dropped logs never enter the batch queue.
pub struct RateLimitedLogProcessor<P> {
    inner: P,
    limiter: Arc<RateLimiter>,
}

impl<P: Debug> Debug for RateLimitedLogProcessor<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RateLimitedLogProcessor")
            .field("inner", &self.inner)
            .field("max_rate", &self.limiter.stats().max_rate)
            .finish()
    }
}

impl<P> RateLimitedLogProcessor<P> {
    /// Create a new rate-limited log processor wrapping the given inner processor.
    pub fn new(inner: P, max_rate: u32) -> Self {
        Self {
            inner,
            limiter: Arc::new(RateLimiter::new(max_rate, "logs")),
        }
    }
}

impl<P: LogProcessor> LogProcessor for RateLimitedLogProcessor<P> {
    fn emit(&self, record: &mut SdkLogRecord, instrumentation: &InstrumentationScope) {
        // Check rate limit before forwarding to inner processor
        if self.limiter.check() {
            self.inner.emit(record, instrumentation);
        }
        // If rate limit exceeded, log is dropped (limiter logs periodically)
    }

    fn force_flush(&self) -> OTelSdkResult {
        self.inner.force_flush()
    }

    fn shutdown_with_timeout(&self, timeout: Duration) -> OTelSdkResult {
        self.limiter.flush_log();
        self.inner.shutdown_with_timeout(timeout)
    }

    fn set_resource(&mut self, resource: &Resource) {
        self.inner.set_resource(resource);
    }
}

/// Convert BatchLogProcessorConfig to OTEL SDK BatchConfig.
impl From<&BatchLogProcessorConfig> for BatchConfig {
    fn from(config: &BatchLogProcessorConfig) -> Self {
        BatchConfigBuilder::default()
            .with_max_queue_size(config.max_queue_size)
            .with_max_export_batch_size(config.max_export_batch_size)
            .with_scheduled_delay(Duration::from_millis(config.schedule_delay))
            .build()
    }
}

/// Convert RateLimitedLogProcessorConfig to OTEL SDK BatchConfig.
impl From<&RateLimitedLogProcessorConfig> for BatchConfig {
    fn from(config: &RateLimitedLogProcessorConfig) -> Self {
        BatchConfigBuilder::default()
            .with_max_queue_size(config.max_queue_size)
            .with_max_export_batch_size(config.max_export_batch_size)
            .with_scheduled_delay(Duration::from_millis(config.schedule_delay))
            .build()
    }
}

/// Creates a batch log processor from configuration.
pub fn build_batch_log_processor<E>(
    exporter: E,
    config: &BatchLogProcessorConfig,
) -> BatchLogProcessor
where
    E: LogExporter + Send + Sync + 'static,
{
    BatchLogProcessor::builder(exporter)
        .with_batch_config(config.into())
        .build()
}

/// Creates a rate-limited batch log processor from configuration.
///
/// This wraps a batch processor with rate limiting to prevent cost overruns.
pub fn build_rate_limited_log_processor<E>(
    exporter: E,
    config: &RateLimitedLogProcessorConfig,
) -> RateLimitedLogProcessor<BatchLogProcessor>
where
    E: LogExporter + Send + Sync + 'static,
{
    let batch_processor = BatchLogProcessor::builder(exporter)
        .with_batch_config(config.into())
        .build();
    RateLimitedLogProcessor::new(batch_processor, config.max_rate)
}
