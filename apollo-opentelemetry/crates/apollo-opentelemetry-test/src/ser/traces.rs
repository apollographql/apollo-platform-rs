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
            status: format!("{:?}", span.status),
        }
    }
}

/// A serializable representation of a span event.
#[derive(Debug, Clone, Serialize)]
pub struct Event {
    /// The event name.
    pub name: String,
    /// Event attributes.
    pub attributes: Vec<(String, String)>,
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
    pub attributes: Vec<(String, String)>,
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

    #[test]
    fn test_is_status_unset_true() {
        assert!(is_status_unset("Unset"));
    }

    #[test]
    fn test_is_status_unset_false() {
        assert!(!is_status_unset("Ok"));
        assert!(!is_status_unset("Error"));
        assert!(!is_status_unset(""));
    }

    #[test]
    fn test_redact_trace_id_invalid() {
        assert_eq!(redact_trace_id(TraceId::INVALID), "invalid");
    }

    #[test]
    fn test_redact_trace_id_valid() {
        let id = TraceId::from_hex("4bf92f3577b34da6a3ce929d0e0e4736").unwrap();
        assert_eq!(redact_trace_id(id), "[trace_id]");
    }

    #[test]
    fn test_redact_span_id_invalid() {
        assert_eq!(redact_span_id(SpanId::INVALID), "invalid");
    }

    #[test]
    fn test_redact_span_id_valid() {
        let id = SpanId::from_hex("00f067aa0ba902b7").unwrap();
        assert_eq!(redact_span_id(id), "[span_id]");
    }

    #[test]
    fn test_span_serialization_minimal() {
        let span = Span {
            name: "test-span".to_string(),
            span_kind: "Internal".to_string(),
            has_parent: false,
            is_sampled: true,
            trace_state: BTreeMap::new(),
            attributes: BTreeMap::new(),
            events: vec![],
            links: vec![],
            status: "Unset".to_string(),
        };
        let json = serde_json::to_string(&span).unwrap();
        // Empty collections and "Unset" status should be skipped
        assert!(!json.contains("trace_state"));
        assert!(!json.contains("attributes"));
        assert!(!json.contains("events"));
        assert!(!json.contains("links"));
        assert!(!json.contains("status"));
        assert!(!json.contains("has_parent")); // false should be skipped
        assert!(json.contains("test-span"));
    }

    #[test]
    fn test_span_serialization_with_parent() {
        let span = Span {
            name: "child-span".to_string(),
            span_kind: "Client".to_string(),
            has_parent: true,
            is_sampled: false,
            trace_state: BTreeMap::new(),
            attributes: BTreeMap::new(),
            events: vec![],
            links: vec![],
            status: "Unset".to_string(),
        };
        let json = serde_json::to_string(&span).unwrap();
        // has_parent: true should be included
        assert!(json.contains("has_parent"));
        assert!(json.contains("true"));
    }

    #[test]
    fn test_span_serialization_with_status() {
        let span = Span {
            name: "error-span".to_string(),
            span_kind: "Server".to_string(),
            has_parent: false,
            is_sampled: true,
            trace_state: BTreeMap::new(),
            attributes: BTreeMap::new(),
            events: vec![],
            links: vec![],
            status: "Error".to_string(),
        };
        let json = serde_json::to_string(&span).unwrap();
        // Non-Unset status should be included
        assert!(json.contains("status"));
        assert!(json.contains("Error"));
    }

    #[test]
    fn test_span_serialization_with_attributes() {
        let mut attributes = BTreeMap::new();
        attributes.insert("http.method".to_string(), "GET".to_string());
        let span = Span {
            name: "http-span".to_string(),
            span_kind: "Client".to_string(),
            has_parent: false,
            is_sampled: true,
            trace_state: BTreeMap::new(),
            attributes,
            events: vec![],
            links: vec![],
            status: "Unset".to_string(),
        };
        let json = serde_json::to_string(&span).unwrap();
        assert!(json.contains("attributes"));
        assert!(json.contains("http.method"));
        assert!(json.contains("GET"));
    }

    #[test]
    fn test_event_serialization() {
        let event = Event {
            name: "exception".to_string(),
            attributes: vec![("message".to_string(), "error occurred".to_string())],
        };
        let json = serde_json::to_string(&event).unwrap();
        assert!(json.contains("exception"));
        assert!(json.contains("message"));
        assert!(json.contains("error occurred"));
    }

    #[test]
    fn test_link_serialization() {
        let link = Link {
            trace_id: "[trace_id]".to_string(),
            span_id: "[span_id]".to_string(),
            attributes: vec![("link.type".to_string(), "parent".to_string())],
        };
        let json = serde_json::to_string(&link).unwrap();
        assert!(json.contains("[trace_id]"));
        assert!(json.contains("[span_id]"));
        assert!(json.contains("link.type"));
    }
}
