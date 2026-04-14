//! Serializable span types for snapshot testing.

use std::collections::BTreeMap;

use opentelemetry::trace::{Event as OtelEvent, SpanId, TraceId};
use opentelemetry_sdk::trace::SpanData;
use serde::Serialize;

/// A span captured during a test, used in snapshots and assertions.
#[derive(Debug, Clone, Serialize)]
pub struct Span {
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
    pub events: Vec<Event>,
    /// Span links.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
    /// The span status (omitted if Unset).
    #[serde(skip_serializing_if = "is_status_unset")]
    pub status: String,
}

fn is_status_unset(status: &str) -> bool {
    status == "Unset"
}

fn format_status(status: &opentelemetry::trace::Status) -> String {
    match status {
        opentelemetry::trace::Status::Unset => "Unset".to_string(),
        opentelemetry::trace::Status::Ok => "Ok".to_string(),
        opentelemetry::trace::Status::Error { description } if description.is_empty() => {
            "Error".to_string()
        }
        opentelemetry::trace::Status::Error { description } => {
            format!("Error: {description}")
        }
    }
}

impl From<SpanData> for Span {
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
            events: span.events.iter().map(Event::from).collect(),
            links: span.links.iter().map(Link::from).collect(),
            status: format_status(&span.status),
        }
    }
}

/// A serializable representation of a span event.
#[derive(Debug, Clone, Serialize)]
pub struct Event {
    /// The event name.
    pub name: String,
    /// Event attributes.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, String>,
}

impl From<&OtelEvent> for Event {
    fn from(event: &OtelEvent) -> Self {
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
pub struct Link {
    /// The linked trace ID (placeholder for deterministic snapshots).
    pub trace_id: String,
    /// The linked span ID (placeholder for deterministic snapshots).
    pub span_id: String,
    /// Link attributes.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, String>,
}

impl From<&opentelemetry::trace::Link> for Link {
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

fn redact_trace_id(id: TraceId) -> String {
    if id == TraceId::INVALID {
        "invalid".to_string()
    } else {
        "[trace_id]".to_string()
    }
}

fn redact_span_id(id: SpanId) -> String {
    if id == SpanId::INVALID {
        "invalid".to_string()
    } else {
        "[span_id]".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use insta::assert_yaml_snapshot;

    #[test]
    fn test_redact_ids() {
        assert_eq!(redact_trace_id(TraceId::INVALID), "invalid");
        assert_eq!(redact_span_id(SpanId::INVALID), "invalid");

        let trace_id = TraceId::from_hex("4bf92f3577b34da6a3ce929d0e0e4736").unwrap();
        let span_id = SpanId::from_hex("00f067aa0ba902b7").unwrap();
        assert_eq!(redact_trace_id(trace_id), "[trace_id]");
        assert_eq!(redact_span_id(span_id), "[span_id]");
    }

    #[test]
    fn test_span_serialization() {
        let mut attributes = BTreeMap::new();
        attributes.insert("http.method".to_string(), "GET".to_string());

        let mut event_attributes = BTreeMap::new();
        event_attributes.insert("message".to_string(), "timeout".to_string());

        let span = Span {
            name: "http-request".to_string(),
            span_kind: "Client".to_string(),
            has_parent: true,
            is_sampled: true,
            trace_state: BTreeMap::new(),
            attributes,
            events: vec![Event {
                name: "exception".to_string(),
                attributes: event_attributes,
            }],
            links: vec![Link {
                trace_id: "[trace_id]".to_string(),
                span_id: "[span_id]".to_string(),
                attributes: BTreeMap::new(),
            }],
            status: "Error".to_string(),
        };
        assert_yaml_snapshot!(span, @r#"
        name: http-request
        span_kind: Client
        has_parent: true
        is_sampled: true
        attributes:
          http.method: GET
        events:
          - name: exception
            attributes:
              message: timeout
        links:
          - trace_id: "[trace_id]"
            span_id: "[span_id]"
        status: Error
        "#);
    }

    #[test]
    fn test_span_serialization_minimal() {
        // Verifies skip_serializing_if behavior
        let span = Span {
            name: "simple".to_string(),
            span_kind: "Internal".to_string(),
            has_parent: false,
            is_sampled: true,
            trace_state: BTreeMap::new(),
            attributes: BTreeMap::new(),
            events: vec![],
            links: vec![],
            status: "Unset".to_string(),
        };
        assert_yaml_snapshot!(span, @r#"
        name: simple
        span_kind: Internal
        is_sampled: true
        "#);
    }
}
