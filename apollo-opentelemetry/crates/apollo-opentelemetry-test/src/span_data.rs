//! Test span builders for creating SpanData in tests.

use std::borrow::Cow;
use std::time::SystemTime;

use opentelemetry::KeyValue;
use opentelemetry::trace::{
    SpanContext, SpanId, SpanKind, Status, TraceFlags, TraceId, TraceState,
};
use opentelemetry_sdk::trace::{SpanData, SpanEvents, SpanLinks};

/// Builder for creating `SpanData` instances for testing.
#[derive(Debug, Clone)]
pub struct SpanDataBuilder {
    name: Cow<'static, str>,
    span_kind: SpanKind,
    trace_id: TraceId,
    span_id: SpanId,
    parent_span_id: SpanId,
    parent_span_is_remote: bool,
    trace_flags: TraceFlags,
    trace_state: TraceState,
    attributes: Vec<KeyValue>,
    status: Status,
}

impl Default for SpanDataBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl SpanDataBuilder {
    /// Creates a new test span builder with default values.
    pub fn new() -> Self {
        Self {
            name: Cow::Borrowed("test-span"),
            span_kind: SpanKind::Internal,
            trace_id: TraceId::from_bytes([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]),
            span_id: SpanId::from_bytes([0, 0, 0, 0, 0, 0, 0, 1]),
            parent_span_id: SpanId::INVALID,
            parent_span_is_remote: false,
            trace_flags: TraceFlags::SAMPLED,
            trace_state: TraceState::NONE,
            attributes: Vec::new(),
            status: Status::Unset,
        }
    }

    /// Sets the span name.
    pub fn name(mut self, name: impl Into<Cow<'static, str>>) -> Self {
        self.name = name.into();
        self
    }

    /// Sets the span kind.
    pub fn kind(mut self, kind: SpanKind) -> Self {
        self.span_kind = kind;
        self
    }

    /// Sets the span as sampled.
    pub fn sampled(mut self) -> Self {
        self.trace_flags = TraceFlags::SAMPLED;
        self
    }

    /// Sets the span as not sampled.
    pub fn not_sampled(mut self) -> Self {
        self.trace_flags = TraceFlags::default();
        self
    }

    /// Sets the trace flags directly.
    pub fn trace_flags(mut self, flags: TraceFlags) -> Self {
        self.trace_flags = flags;
        self
    }

    /// Sets the trace state.
    pub fn trace_state(mut self, state: TraceState) -> Self {
        self.trace_state = state;
        self
    }

    /// Adds an attribute to the span.
    pub fn attribute(
        mut self,
        key: impl Into<opentelemetry::Key>,
        value: impl Into<opentelemetry::Value>,
    ) -> Self {
        self.attributes.push(KeyValue::new(key, value));
        self
    }

    /// Sets the span status.
    pub fn status(mut self, status: Status) -> Self {
        self.status = status;
        self
    }

    /// Sets the parent span ID.
    pub fn parent(mut self, parent_span_id: SpanId) -> Self {
        self.parent_span_id = parent_span_id;
        self
    }

    /// Sets the trace ID.
    pub fn trace_id(mut self, trace_id: TraceId) -> Self {
        self.trace_id = trace_id;
        self
    }

    /// Sets the span ID.
    pub fn span_id(mut self, span_id: SpanId) -> Self {
        self.span_id = span_id;
        self
    }

    /// Builds the `SpanData`.
    pub fn build(self) -> SpanData {
        SpanData {
            span_context: SpanContext::new(
                self.trace_id,
                self.span_id,
                self.trace_flags,
                false,
                self.trace_state,
            ),
            parent_span_id: self.parent_span_id,
            parent_span_is_remote: self.parent_span_is_remote,
            span_kind: self.span_kind,
            name: self.name,
            start_time: SystemTime::UNIX_EPOCH,
            end_time: SystemTime::UNIX_EPOCH,
            attributes: self.attributes,
            dropped_attributes_count: 0,
            events: SpanEvents::default(),
            links: SpanLinks::default(),
            status: self.status,
            instrumentation_scope: Default::default(),
        }
    }
}

/// Creates a `SpanData` instance for testing.
///
/// # Examples
///
/// ```ignore
/// // Simple span with default options (sampled)
/// let data = span_data!("my-span");
///
/// // Span with sampling option
/// let data = span_data!("my-span", sampled);
/// let data = span_data!("my-span", not_sampled);
///
/// // Span with attributes
/// let data = span_data!("my-span", "key" => "value");
/// let data = span_data!("my-span", "key1" => "value1", "key2" => 42);
///
/// // Span with parent
/// let data = span_data!("my-span", parent: parent_span_id);
///
/// // Combining options
/// let data = span_data!("my-span", sampled, "key" => "value", parent: parent_id);
/// ```
#[macro_export]
macro_rules! span_data {
    // Base case: just a name
    ($name:expr) => {
        $crate::SpanDataBuilder::new().name($name).build()
    };
    // Name with options
    ($name:expr, $($rest:tt)+) => {{
        let builder = $crate::SpanDataBuilder::new().name($name);
        $crate::span_data!(@build builder, $($rest)+)
    }};
    // Internal: process options and build
    (@build $builder:expr, ) => {
        $builder.build()
    };
    (@build $builder:expr, sampled) => {
        $builder.sampled().build()
    };
    (@build $builder:expr, not_sampled) => {
        $builder.not_sampled().build()
    };
    (@build $builder:expr, sampled, $($rest:tt)+) => {
        $crate::span_data!(@build $builder.sampled(), $($rest)+)
    };
    (@build $builder:expr, not_sampled, $($rest:tt)+) => {
        $crate::span_data!(@build $builder.not_sampled(), $($rest)+)
    };
    (@build $builder:expr, parent: $parent:expr) => {
        $builder.parent($parent).build()
    };
    (@build $builder:expr, parent: $parent:expr, $($rest:tt)+) => {
        $crate::span_data!(@build $builder.parent($parent), $($rest)+)
    };
    (@build $builder:expr, $key:literal => $value:expr) => {
        $builder.attribute($key, $value).build()
    };
    (@build $builder:expr, $key:literal => $value:expr, $($rest:tt)+) => {
        $crate::span_data!(@build $builder.attribute($key, $value), $($rest)+)
    };
}
