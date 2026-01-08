//! Test context for isolated telemetry capture.
//!
//! `TelemetryContext` provides test-local telemetry isolation without requiring
//! changes to application code. It automatically registers on creation and
//! shuts down providers on drop.

use std::sync::Arc;

use crate::providers::{TestProviders, create_test_providers};
use crate::ser::{SerializableLog, SerializableMetric, SerializableSpan};

/// A test context that captures telemetry in isolation.
///
/// When created, `TelemetryContext` creates isolated providers and registers them
/// with the global telemetry system. All spans and logs created in the same thread
/// are captured by this context. On drop, providers are shut down and removed
/// from the registry.
///
/// # Example
///
/// ```ignore
/// use apollo_opentelemetry_test::TelemetryContext;
///
/// #[tokio::test]
/// async fn test_async_spans() {
///     let ctx = TelemetryContext::new();
///
///     // Application code using tracing - works unchanged
///     my_service_function().await;
///
///     // Assert on captured telemetry
///     assert_eq!(ctx.spans().len(), 1);
///     assert_eq!(ctx.logs().len(), 2);
/// }
/// ```
pub struct TelemetryContext {
    providers: Arc<TestProviders>,
}

impl std::fmt::Debug for TelemetryContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TelemetryContext")
            .field("span_count", &self.spans().len())
            .field("log_count", &self.logs().len())
            .field("metric_count", &self.metrics().len())
            .finish()
    }
}

impl Default for TelemetryContext {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryContext {
    /// Create a new telemetry context.
    ///
    /// This creates isolated providers and registers them with the global
    /// `RuntimeAwareTracerProvider` and `RuntimeAwareLogger` so they dispatch to them.
    pub fn new() -> Self {
        let providers = create_test_providers();
        Self { providers }
    }

    // ---- Span methods ----

    /// Returns the captured spans as serializable structures.
    ///
    /// The spans are returned in the order they were completed.
    pub fn spans(&self) -> Vec<SerializableSpan> {
        self.providers
            .collect_spans()
            .into_iter()
            .map(SerializableSpan::from)
            .collect()
    }

    // ---- Log methods ----

    /// Returns the captured logs as serializable structures.
    ///
    /// The logs are returned in the order they were emitted.
    pub fn logs(&self) -> Vec<SerializableLog> {
        self.providers
            .logs
            .lock()
            .map(|logs| logs.iter().map(SerializableLog::from).collect())
            .unwrap_or_default()
    }

    /// Returns logs filtered by level as serializable structures.
    pub fn logs_at_level(&self, level: log::Level) -> Vec<SerializableLog> {
        self.providers
            .logs
            .lock()
            .map(|logs| {
                logs.iter()
                    .filter(|l| l.level == level)
                    .map(SerializableLog::from)
                    .collect()
            })
            .unwrap_or_default()
    }

    // ---- Metrics methods ----

    /// Returns the captured metrics as serializable structures.
    ///
    /// The metrics are sorted by name for deterministic output.
    pub fn metrics(&self) -> Vec<SerializableMetric> {
        self.providers.collect_metrics()
    }

    /// Returns the number of captured metrics.
    pub fn metric_count(&self) -> usize {
        self.metrics().len()
    }
}

impl Drop for TelemetryContext {
    fn drop(&mut self) {
        self.providers.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_context_creation_sync() {
        let ctx = TelemetryContext::new();
        assert_eq!(ctx.spans().len(), 0);
        assert_eq!(ctx.logs().len(), 0);
    }

    #[tokio::test]
    async fn test_context_creation_async() {
        let ctx = TelemetryContext::new();
        assert_eq!(ctx.spans().len(), 0);
        assert_eq!(ctx.logs().len(), 0);
    }

    #[test]
    #[should_panic(expected = "TelemetryContext already active")]
    fn test_nested_context_panics_sync() {
        let _ctx1 = TelemetryContext::new();
        let _ctx2 = TelemetryContext::new();
    }

    #[tokio::test]
    #[should_panic(expected = "TelemetryContext already active")]
    async fn test_nested_context_panics_async() {
        let _ctx1 = TelemetryContext::new();
        let _ctx2 = TelemetryContext::new();
    }

    #[test]
    fn test_sequential_contexts_work() {
        {
            let _ctx = TelemetryContext::new();
        }
        let _ctx = TelemetryContext::new();
    }
}
