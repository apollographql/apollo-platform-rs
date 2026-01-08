//! Rate-limited span processor.
//!
//! Provides cost protection by limiting the number of spans processed per second.
//! Spans exceeding the rate limit are dropped with periodic logging to avoid spam.

use std::fmt::Debug;
use std::sync::Arc;
use std::time::Duration;

use opentelemetry::Context;
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::trace::{
    BatchConfig, BatchConfigBuilder, BatchSpanProcessor, Span, SpanData, SpanExporter,
    SpanProcessor,
};

use super::super::RateLimiter;
use crate::config::{BatchSpanProcessorConfig, RateLimitedSpanProcessorConfig};

/// A span processor that applies rate limiting before delegating to the inner processor.
///
/// Spans exceeding the configured rate limit are dropped with periodic logging
/// to avoid log spam. This provides cost protection against runaway telemetry
/// from misconfiguration (e.g., infinite loops) or unexpected load.
///
/// The rate limiter wraps the batch processor, dropping spans before they
/// consume queue space. This is more efficient than rate limiting at the
/// exporter level because dropped spans never enter the batch queue.
pub struct RateLimitedSpanProcessor<P> {
    inner: P,
    limiter: Arc<RateLimiter>,
}

impl<P: Debug> Debug for RateLimitedSpanProcessor<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RateLimitedSpanProcessor")
            .field("inner", &self.inner)
            .field("max_rate", &self.limiter.stats().max_rate)
            .finish()
    }
}

impl<P> RateLimitedSpanProcessor<P> {
    /// Create a new rate-limited span processor wrapping the given inner processor.
    pub fn new(inner: P, max_rate: u32) -> Self {
        Self {
            inner,
            limiter: Arc::new(RateLimiter::new(max_rate, "spans")),
        }
    }
}

impl<P: SpanProcessor> SpanProcessor for RateLimitedSpanProcessor<P> {
    fn on_start(&self, span: &mut Span, cx: &Context) {
        // Always forward on_start - rate limiting happens on_end
        self.inner.on_start(span, cx);
    }

    fn on_end(&self, span: SpanData) {
        // Check rate limit before forwarding to inner processor
        if self.limiter.check() {
            self.inner.on_end(span);
        }
        // If rate limit exceeded, span is dropped (limiter logs periodically)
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

/// Convert BatchSpanProcessorConfig to OTEL SDK BatchConfig.
impl From<&BatchSpanProcessorConfig> for BatchConfig {
    fn from(config: &BatchSpanProcessorConfig) -> Self {
        BatchConfigBuilder::default()
            .with_max_queue_size(config.max_queue_size)
            .with_max_export_batch_size(config.max_export_batch_size)
            .with_scheduled_delay(Duration::from_millis(config.schedule_delay))
            .build()
    }
}

/// Convert RateLimitedSpanProcessorConfig to OTEL SDK BatchConfig.
impl From<&RateLimitedSpanProcessorConfig> for BatchConfig {
    fn from(config: &RateLimitedSpanProcessorConfig) -> Self {
        BatchConfigBuilder::default()
            .with_max_queue_size(config.max_queue_size)
            .with_max_export_batch_size(config.max_export_batch_size)
            .with_scheduled_delay(Duration::from_millis(config.schedule_delay))
            .build()
    }
}

/// Creates a batch span processor from configuration.
pub fn build_batch_span_processor<E>(
    exporter: E,
    config: &BatchSpanProcessorConfig,
) -> BatchSpanProcessor
where
    E: SpanExporter + Send + 'static,
{
    BatchSpanProcessor::new(exporter, config.into())
}

/// Creates a rate-limited batch span processor from configuration.
///
/// This wraps a batch processor with rate limiting to prevent cost overruns.
pub fn build_rate_limited_span_processor<E>(
    exporter: E,
    config: &RateLimitedSpanProcessorConfig,
) -> RateLimitedSpanProcessor<BatchSpanProcessor>
where
    E: SpanExporter + Send + 'static,
{
    let batch_processor = BatchSpanProcessor::new(exporter, config.into());
    RateLimitedSpanProcessor::new(batch_processor, config.max_rate)
}
