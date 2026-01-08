//! Serializable span types for snapshot testing.

use std::collections::BTreeMap;

use opentelemetry::trace::{Event, SpanId, TraceId};
use opentelemetry_sdk::trace::SpanData;
use serde::Serialize;

/// A serializable representation of span data for snapshot testing.
///
/// This structure captures the essential span information in a format
/// suitable for YAML serialization and human-readable diffs.
#[derive(Debug, Clone, Serialize)]
pub struct SerializableSpan {
    /// The span name.
    pub name: String,
    /// The span kind (client, server, producer, consumer, internal).
    pub span_kind: String,
    /// Whether this span has a parent.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_parent: bool,
    /// Whether the span is sampled.
    pub is_sampled: bool,
    /// The trace state entries as a map.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub trace_state: BTreeMap<String, String>,
    /// Span attributes as key-value pairs.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, String>,
    /// Span events.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<SerializableEvent>,
    /// Span links.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<SerializableLink>,
    /// The span status (omitted if Unset).
    #[serde(skip_serializing_if = "is_status_unset")]
    pub status: String,
}

fn is_status_unset(status: &str) -> bool {
    status == "Unset"
}

impl From<SpanData> for SerializableSpan {
    fn from(span: SpanData) -> Self {
        Self {
            name: span.name.to_string(),
            span_kind: format!("{:?}", span.span_kind),
            has_parent: span.parent_span_id != SpanId::INVALID,
            is_sampled: span.span_context.trace_flags().is_sampled(),
            trace_state: span
                .span_context
                .trace_state()
                .header()
                .split(',')
                .filter(|s| !s.is_empty())
                .map(|entry| {
                    let mut parts = entry.splitn(2, '=');
                    let key = parts.next().unwrap_or("").to_string();
                    let value = parts.next().unwrap_or("").to_string();
                    (key, value)
                })
                .collect(),
            attributes: span
                .attributes
                .iter()
                .map(|kv| (kv.key.to_string(), format!("{}", kv.value)))
                .collect(),
            events: span.events.iter().map(SerializableEvent::from).collect(),
            links: span.links.iter().map(SerializableLink::from).collect(),
            status: format!("{:?}", span.status),
        }
    }
}

/// A serializable representation of a span event.
#[derive(Debug, Clone, Serialize)]
pub struct SerializableEvent {
    /// The event name.
    pub name: String,
    /// Event attributes.
    pub attributes: Vec<(String, String)>,
}

impl From<&Event> for SerializableEvent {
    fn from(event: &Event) -> Self {
        Self {
            name: event.name.to_string(),
            attributes: event
                .attributes
                .iter()
                .map(|kv| (kv.key.to_string(), format!("{}", kv.value)))
                .collect(),
        }
    }
}

/// A serializable representation of a span link.
#[derive(Debug, Clone, Serialize)]
pub struct SerializableLink {
    /// The linked trace ID (redacted).
    pub trace_id: String,
    /// The linked span ID (redacted).
    pub span_id: String,
    /// Link attributes.
    pub attributes: Vec<(String, String)>,
}

impl From<&opentelemetry::trace::Link> for SerializableLink {
    fn from(link: &opentelemetry::trace::Link) -> Self {
        Self {
            trace_id: redact_trace_id(link.span_context.trace_id()),
            span_id: redact_span_id(link.span_context.span_id()),
            attributes: link
                .attributes
                .iter()
                .map(|kv| (kv.key.to_string(), format!("{}", kv.value)))
                .collect(),
        }
    }
}

/// Redacts a trace ID to a stable placeholder for snapshot testing.
fn redact_trace_id(id: TraceId) -> String {
    if id == TraceId::INVALID {
        "invalid".to_string()
    } else {
        "[trace_id]".to_string()
    }
}

/// Redacts a span ID to a stable placeholder for snapshot testing.
fn redact_span_id(id: SpanId) -> String {
    if id == SpanId::INVALID {
        "invalid".to_string()
    } else {
        "[span_id]".to_string()
    }
}
