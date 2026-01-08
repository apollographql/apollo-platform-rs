//! Test utilities for OpenTelemetry.
//!
//! This crate provides utilities for testing OpenTelemetry instrumentation,
//! including snapshot-based span and metric assertions using insta.
//!
//! # Test Isolation
//!
//! When tests run concurrently, they can interfere with each other through shared
//! global telemetry providers. This crate solves this with [`TelemetryContext`], which
//! provides test-local isolation without requiring changes to application code.
//!
//! ```ignore
//! use apollo_opentelemetry_test::TelemetryContext;
//!
//! #[tokio::test]
//! async fn test_my_service() {
//!     let ctx = TelemetryContext::new();
//!
//!     // Application code using tracing - works unchanged
//!     my_service_function().await;
//!
//!     // Assert on captured telemetry
//!     assert_eq!(ctx.spans().len(), 1);
//! }
//! ```
//!
//! The isolation works by:
//! 1. Each test gets its own `SdkTracerProvider` with isolated span collection
//! 2. Thread-local storage routes spans to the correct test's provider
//! 3. Automatic cleanup when `TelemetryContext` is dropped

mod context;
mod install;
mod providers;
mod ser;
mod snapshot;
mod span_data;

pub use context::TelemetryContext;
pub use providers::{RuntimeAwareMeterProvider, RuntimeAwareTracerProvider};
pub use ser::{
    SerializableDataPoint, SerializableEvent, SerializableHistogramPoint, SerializableLink,
    SerializableLog, SerializableMetric, SerializableMetricData, SerializableSpan,
    SerializableValue,
};
pub use snapshot::{SnapshotSpanProcessor, TestMeterProvider, TestTracerProvider};
pub use span_data::SpanDataBuilder;

/// Re-export insta for use in macros.
pub use insta;

/// Re-export opentelemetry types commonly used in tests.
pub use opentelemetry::trace::{SpanId, SpanKind, Status, TraceFlags, TraceId, TraceState};
pub use opentelemetry_sdk::trace::SpanData;

/// Creates a [`SnapshotSpanProcessor`] that asserts spans against a file snapshot on drop.
///
/// # Example
///
/// ```ignore
/// use apollo_opentelemetry_test::assert_trace_snapshot;
///
/// #[test]
/// fn test_my_spans() {
///     let processor = assert_trace_snapshot!();
///     // ... use processor with tracer provider
///     // ... run code that creates spans
///     // Snapshot assertion happens automatically on drop
/// }
/// ```
#[macro_export]
macro_rules! assert_trace_snapshot {
    () => {{
        fn f() {}
        fn type_name_of<T>(_: T) -> &'static str {
            std::any::type_name::<T>()
        }
        let name = type_name_of(f);
        // Remove "::f" suffix and extract just the test function name
        let name = &name[..name.len() - 3];
        let name = name.rsplit("::").next().unwrap_or(name).to_string();
        $crate::SnapshotSpanProcessor::new(Box::new(move |spans: Vec<$crate::SerializableSpan>| {
            $crate::insta::assert_yaml_snapshot!(name, spans);
        }))
    }};
}

/// Creates a [`SnapshotSpanProcessor`] that asserts spans against an inline snapshot on drop.
///
/// # Example
///
/// ```ignore
/// use apollo_opentelemetry_test::assert_inline_trace_snapshot;
///
/// #[test]
/// fn test_my_spans() {
///     let processor = assert_inline_trace_snapshot!();
///     // ... use processor with tracer provider
///     // ... run code that creates spans
///     // Snapshot assertion happens automatically on drop
/// }
/// ```
#[macro_export]
macro_rules! assert_inline_trace_snapshot {
    () => {{
        $crate::SnapshotSpanProcessor::new(Box::new(|spans: Vec<$crate::SerializableSpan>| {
            $crate::insta::assert_yaml_snapshot!(spans);
        }))
    }};
    ($snapshot:literal) => {{
        $crate::SnapshotSpanProcessor::new(Box::new(|spans: Vec<$crate::SerializableSpan>| {
            $crate::insta::assert_yaml_snapshot!(spans, @$snapshot);
        }))
    }};
}

/// Creates a [`TestTracerProvider`] that asserts spans against a file snapshot on drop.
///
/// # Example
///
/// ```ignore
/// use apollo_opentelemetry_test::test_tracer_provider;
/// use opentelemetry::trace::Tracer;
///
/// #[test]
/// fn test_my_spans() {
///     let provider = test_tracer_provider!();
///     let tracer = provider.tracer("my-service");
///     tracer.in_span("my-span", |_| {
///         // ... do work
///     });
///     // Snapshot assertion happens automatically on drop
/// }
/// ```
#[macro_export]
macro_rules! test_tracer_provider {
    () => {{
        fn f() {}
        fn type_name_of<T>(_: T) -> &'static str {
            std::any::type_name::<T>()
        }
        let name = type_name_of(f);
        // Remove "::f" suffix and extract just the test function name
        let name = &name[..name.len() - 3];
        let name = name.rsplit("::").next().unwrap_or(name).to_string();
        $crate::TestTracerProvider::new(Box::new(move |spans: Vec<$crate::SerializableSpan>| {
            $crate::insta::assert_yaml_snapshot!(name, spans);
        }))
    }};
}

/// Creates a [`TestTracerProvider`] that asserts spans against an inline snapshot on drop.
///
/// # Example
///
/// ```ignore
/// use apollo_opentelemetry_test::test_tracer_provider_inline;
/// use opentelemetry::trace::Tracer;
///
/// #[test]
/// fn test_my_spans() {
///     let provider = test_tracer_provider_inline!(r#"
/// - name: my-span
///   span_kind: Internal
///   is_sampled: true
/// "#);
///     let tracer = provider.tracer("my-service");
///     tracer.in_span("my-span", |_| {
///         // ... do work
///     });
///     // Snapshot assertion happens automatically on drop
/// }
/// ```
#[macro_export]
macro_rules! test_tracer_provider_inline {
    () => {{
        $crate::TestTracerProvider::new(Box::new(|spans: Vec<$crate::SerializableSpan>| {
            $crate::insta::assert_yaml_snapshot!(spans);
        }))
    }};
    ($snapshot:literal) => {{
        $crate::TestTracerProvider::new(Box::new(|spans: Vec<$crate::SerializableSpan>| {
            $crate::insta::assert_yaml_snapshot!(spans, @$snapshot);
        }))
    }};
}

/// Creates a [`TestMeterProvider`] that asserts metrics against a file snapshot on drop.
///
/// # Example
///
/// ```ignore
/// use apollo_opentelemetry_test::test_meter_provider;
///
/// #[test]
/// fn test_my_metrics() {
///     let provider = test_meter_provider!();
///     let meter = provider.meter("my-service");
///     let counter = meter.u64_counter("requests").build();
///     counter.add(1, &[]);
///     // Snapshot assertion happens automatically on drop
/// }
/// ```
#[macro_export]
macro_rules! test_meter_provider {
    () => {{
        fn f() {}
        fn type_name_of<T>(_: T) -> &'static str {
            std::any::type_name::<T>()
        }
        let name = type_name_of(f);
        // Remove "::f" suffix and extract just the test function name
        let name = &name[..name.len() - 3];
        let name = name.rsplit("::").next().unwrap_or(name).to_string();
        $crate::TestMeterProvider::new(Box::new(move |metrics: Vec<$crate::SerializableMetric>| {
            $crate::insta::assert_yaml_snapshot!(name, metrics);
        }))
    }};
}

/// Creates a [`TestMeterProvider`] that asserts metrics against an inline snapshot on drop.
///
/// # Example
///
/// ```ignore
/// use apollo_opentelemetry_test::test_meter_provider_inline;
///
/// #[test]
/// fn test_my_metrics() {
///     let provider = test_meter_provider_inline!(r#"
/// - name: requests
///   data:
///     type: Sum
///     data_points:
///       - value: 1
/// "#);
///     let meter = provider.meter("my-service");
///     let counter = meter.u64_counter("requests").build();
///     counter.add(1, &[]);
///     // Snapshot assertion happens automatically on drop
/// }
/// ```
#[macro_export]
macro_rules! test_meter_provider_inline {
    () => {{
        $crate::TestMeterProvider::new(Box::new(|metrics: Vec<$crate::SerializableMetric>| {
            $crate::insta::assert_yaml_snapshot!(metrics);
        }))
    }};
    ($snapshot:literal) => {{
        $crate::TestMeterProvider::new(Box::new(|metrics: Vec<$crate::SerializableMetric>| {
            $crate::insta::assert_yaml_snapshot!(metrics, @$snapshot);
        }))
    }};
}

/// Asserts that a log with the given message exists.
///
/// # Example
///
/// ```ignore
/// use apollo_opentelemetry_test::{TelemetryContext, assert_log};
/// use log::info;
///
/// let ctx = TelemetryContext::new();
/// info!("hello");
/// assert_log!(ctx, "hello");
/// assert_log!(ctx, "hello", level = log::Level::Info);
/// assert_log!(ctx, "hello", "key" => "value");
/// assert_log!(ctx, "hello", level = log::Level::Info, "key" => "value");
/// ```
#[macro_export]
macro_rules! assert_log {
    ($ctx:expr, $msg:expr) => {{
        let logs = $ctx.logs();
        assert!(
            logs.iter().any(|l| l.message == $msg),
            "expected log message {:?} not found in {:?}",
            $msg,
            logs.iter().map(|l| &l.message).collect::<Vec<_>>()
        );
    }};
    ($ctx:expr, $msg:expr, level = $level:expr) => {{
        let logs = $ctx.logs();
        let level_str = format!("{:?}", $level);
        assert!(
            logs.iter().any(|l| l.message == $msg && l.level == level_str),
            "expected log message {:?} with level {:?} not found",
            $msg,
            $level
        );
    }};
    ($ctx:expr, $msg:expr, $($key:expr => $value:expr),+ $(,)?) => {{
        let logs = $ctx.logs();
        let matching = logs.iter().find(|l| {
            l.message == $msg && {
                $(l.attributes.get($key) == Some(&$value.to_string()) &&)+ true
            }
        });
        assert!(
            matching.is_some(),
            "expected log message {:?} with attributes {:?} not found. Logs: {:?}",
            $msg,
            vec![$(($key, $value)),+],
            logs.iter().map(|l| (&l.message, &l.attributes)).collect::<Vec<_>>()
        );
    }};
    ($ctx:expr, $msg:expr, level = $level:expr, $($key:expr => $value:expr),+ $(,)?) => {{
        let logs = $ctx.logs();
        let level_str = format!("{:?}", $level);
        let matching = logs.iter().find(|l| {
            l.message == $msg && l.level == level_str && {
                $(l.attributes.get($key) == Some(&$value.to_string()) &&)+ true
            }
        });
        assert!(
            matching.is_some(),
            "expected log message {:?} with level {:?} and attributes {:?} not found",
            $msg,
            $level,
            vec![$(($key, $value)),+]
        );
    }};
}

/// Asserts that a span with the given name exists.
///
/// # Example
///
/// ```ignore
/// use apollo_opentelemetry_test::{TelemetryContext, assert_span};
///
/// let ctx = TelemetryContext::new();
/// // ... create spans ...
/// assert_span!(ctx, "my-span");
/// assert_span!(ctx, "my-span", kind = SpanKind::Server);
/// assert_span!(ctx, "my-span", "http.method" => "GET");
/// assert_span!(ctx, "my-span", kind = SpanKind::Server, "http.method" => "GET");
/// ```
#[macro_export]
macro_rules! assert_span {
    ($ctx:expr, $name:expr) => {{
        let spans = $ctx.spans();
        assert!(
            spans.iter().any(|s| s.name == $name),
            "expected span {:?} not found in {:?}",
            $name,
            spans.iter().map(|s| &s.name).collect::<Vec<_>>()
        );
    }};
    ($ctx:expr, $name:expr, kind = $kind:expr) => {{
        let spans = $ctx.spans();
        assert!(
            spans.iter().any(|s| s.name == $name && s.span_kind == format!("{:?}", $kind)),
            "expected span {:?} with kind {:?} not found",
            $name,
            $kind
        );
    }};
    ($ctx:expr, $name:expr, $($key:expr => $value:expr),+ $(,)?) => {{
        let spans = $ctx.spans();
        let matching = spans.iter().find(|s| {
            s.name == $name && {
                $(s.attributes.get($key) == Some(&$value.to_string()) &&)+ true
            }
        });
        assert!(
            matching.is_some(),
            "expected span {:?} with attributes {:?} not found. Spans: {:?}",
            $name,
            vec![$(($key, $value)),+],
            spans.iter().map(|s| (&s.name, &s.attributes)).collect::<Vec<_>>()
        );
    }};
    ($ctx:expr, $name:expr, kind = $kind:expr, $($key:expr => $value:expr),+ $(,)?) => {{
        let spans = $ctx.spans();
        let matching = spans.iter().find(|s| {
            s.name == $name && s.span_kind == format!("{:?}", $kind) && {
                $(s.attributes.get($key) == Some(&$value.to_string()) &&)+ true
            }
        });
        assert!(
            matching.is_some(),
            "expected span {:?} with kind {:?} and attributes {:?} not found",
            $name,
            $kind,
            vec![$(($key, $value)),+]
        );
    }};
}

/// Asserts that a metric with the given name exists.
///
/// # Example
///
/// ```ignore
/// use apollo_opentelemetry_test::{TelemetryContext, assert_metric};
///
/// let ctx = TelemetryContext::new();
/// // ... record metrics ...
/// assert_metric!(ctx, "requests");
/// assert_metric!(ctx, "requests", "method" => "GET");
/// ```
#[macro_export]
macro_rules! assert_metric {
    ($ctx:expr, $name:expr) => {{
        let metrics = $ctx.metrics();
        assert!(
            metrics.iter().any(|m| m.name == $name),
            "expected metric {:?} not found in {:?}",
            $name,
            metrics.iter().map(|m| &m.name).collect::<Vec<_>>()
        );
    }};
    ($ctx:expr, $name:expr, $($key:expr => $value:expr),+ $(,)?) => {{
        let metrics = $ctx.metrics();
        let matching = metrics.iter().find(|m| {
            if m.name != $name {
                return false;
            }
            // Check if any data point has the expected attributes
            match &m.data {
                $crate::SerializableMetricData::Sum { data_points, .. } |
                $crate::SerializableMetricData::Gauge { data_points } => {
                    data_points.iter().any(|dp| {
                        $(dp.attributes.get($key) == Some(&$value.to_string()) &&)+ true
                    })
                }
                $crate::SerializableMetricData::Histogram { data_points, .. } => {
                    data_points.iter().any(|dp| {
                        $(dp.attributes.get($key) == Some(&$value.to_string()) &&)+ true
                    })
                }
                $crate::SerializableMetricData::Unknown => false,
            }
        });
        assert!(
            matching.is_some(),
            "expected metric {:?} with attributes {:?} not found in {:?}",
            $name,
            vec![$(($key, $value)),+],
            metrics.iter().map(|m| &m.name).collect::<Vec<_>>()
        );
    }};
}
