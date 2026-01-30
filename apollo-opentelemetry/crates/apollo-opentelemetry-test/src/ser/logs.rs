//! Serializable log types for snapshot testing.

use std::collections::BTreeMap;

use opentelemetry::logs::{AnyValue, Severity};
use opentelemetry_sdk::logs::in_memory_exporter::LogDataWithResource;
use serde::Serialize;

/// A log record captured during a test, used in snapshots and assertions.
#[derive(Debug, Clone, Serialize)]
pub struct Log {
    /// The log level (Debug, Info, Warn, Error, Trace).
    pub level: String,
    /// The log message.
    pub message: String,
    /// The log target (usually the module path).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub target: String,
    /// Structured key-value pairs from the log record.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, String>,
}

impl From<&LogDataWithResource> for Log {
    fn from(log: &LogDataWithResource) -> Self {
        // Convert severity to level string (prefer severity_number for consistent formatting)
        let level = log
            .record
            .severity_number()
            .map(severity_to_string)
            .or_else(|| log.record.severity_text().map(String::from))
            .unwrap_or_default();

        // Extract body as message
        let message = log.record.body().map(format_any_value).unwrap_or_default();

        // Extract target
        let target = log
            .record
            .target()
            .map(|t| t.to_string())
            .unwrap_or_default();

        // Convert attributes to BTreeMap<String, String>
        let attributes: BTreeMap<String, String> = log
            .record
            .attributes_iter()
            .map(|(k, v)| (k.to_string(), format_any_value(v)))
            .collect();

        Self {
            level,
            message,
            target,
            attributes,
        }
    }
}

impl From<LogDataWithResource> for Log {
    fn from(log: LogDataWithResource) -> Self {
        Self::from(&log)
    }
}

/// Convert OTel Severity to a string representation.
fn severity_to_string(severity: Severity) -> String {
    match severity {
        Severity::Trace | Severity::Trace2 | Severity::Trace3 | Severity::Trace4 => {
            "Trace".to_string()
        }
        Severity::Debug | Severity::Debug2 | Severity::Debug3 | Severity::Debug4 => {
            "Debug".to_string()
        }
        Severity::Info | Severity::Info2 | Severity::Info3 | Severity::Info4 => "Info".to_string(),
        Severity::Warn | Severity::Warn2 | Severity::Warn3 | Severity::Warn4 => "Warn".to_string(),
        Severity::Error | Severity::Error2 | Severity::Error3 | Severity::Error4 => {
            "Error".to_string()
        }
        Severity::Fatal | Severity::Fatal2 | Severity::Fatal3 | Severity::Fatal4 => {
            "Fatal".to_string()
        }
    }
}

/// Format an OTel AnyValue as a string.
fn format_any_value(value: &AnyValue) -> String {
    match value {
        AnyValue::Int(i) => i.to_string(),
        AnyValue::Double(d) => d.to_string(),
        AnyValue::String(s) => s.to_string(),
        AnyValue::Boolean(b) => b.to_string(),
        AnyValue::Bytes(b) => format!("{:?}", b),
        AnyValue::ListAny(list) => {
            let items: Vec<String> = list.iter().map(format_any_value).collect();
            format!("[{}]", items.join(", "))
        }
        AnyValue::Map(map) => {
            let items: Vec<String> = map
                .iter()
                .map(|(k, v)| format!("{}={}", k, format_any_value(v)))
                .collect();
            format!("{{{}}}", items.join(", "))
        }
        _ => format!("{:?}", value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentelemetry::Key;
    use std::collections::HashMap;

    #[test]
    fn test_severity_to_string_trace() {
        assert_eq!(severity_to_string(Severity::Trace), "Trace");
        assert_eq!(severity_to_string(Severity::Trace2), "Trace");
        assert_eq!(severity_to_string(Severity::Trace3), "Trace");
        assert_eq!(severity_to_string(Severity::Trace4), "Trace");
    }

    #[test]
    fn test_severity_to_string_debug() {
        assert_eq!(severity_to_string(Severity::Debug), "Debug");
        assert_eq!(severity_to_string(Severity::Debug2), "Debug");
    }

    #[test]
    fn test_severity_to_string_info() {
        assert_eq!(severity_to_string(Severity::Info), "Info");
        assert_eq!(severity_to_string(Severity::Info2), "Info");
    }

    #[test]
    fn test_severity_to_string_warn() {
        assert_eq!(severity_to_string(Severity::Warn), "Warn");
        assert_eq!(severity_to_string(Severity::Warn2), "Warn");
    }

    #[test]
    fn test_severity_to_string_error() {
        assert_eq!(severity_to_string(Severity::Error), "Error");
        assert_eq!(severity_to_string(Severity::Error2), "Error");
    }

    #[test]
    fn test_severity_to_string_fatal() {
        assert_eq!(severity_to_string(Severity::Fatal), "Fatal");
        assert_eq!(severity_to_string(Severity::Fatal2), "Fatal");
        assert_eq!(severity_to_string(Severity::Fatal3), "Fatal");
        assert_eq!(severity_to_string(Severity::Fatal4), "Fatal");
    }

    #[test]
    fn test_format_any_value_int() {
        assert_eq!(format_any_value(&AnyValue::Int(42)), "42");
        assert_eq!(format_any_value(&AnyValue::Int(-100)), "-100");
    }

    #[test]
    fn test_format_any_value_double() {
        assert_eq!(format_any_value(&AnyValue::Double(3.14)), "3.14");
    }

    #[test]
    fn test_format_any_value_string() {
        assert_eq!(
            format_any_value(&AnyValue::String("hello".into())),
            "hello"
        );
    }

    #[test]
    fn test_format_any_value_boolean() {
        assert_eq!(format_any_value(&AnyValue::Boolean(true)), "true");
        assert_eq!(format_any_value(&AnyValue::Boolean(false)), "false");
    }

    #[test]
    fn test_format_any_value_bytes() {
        let bytes = vec![0x48, 0x65, 0x6c, 0x6c, 0x6f]; // "Hello" in ASCII
        let result = format_any_value(&AnyValue::Bytes(bytes.into()));
        assert!(result.contains("72")); // 0x48 = 72
    }

    #[test]
    fn test_format_any_value_list() {
        let list = vec![AnyValue::Int(1), AnyValue::Int(2), AnyValue::Int(3)];
        assert_eq!(
            format_any_value(&AnyValue::ListAny(list.into())),
            "[1, 2, 3]"
        );
    }

    #[test]
    fn test_format_any_value_map() {
        let mut map = HashMap::new();
        map.insert(Key::new("key"), AnyValue::Int(42));
        let result = format_any_value(&AnyValue::Map(map.into()));
        assert_eq!(result, "{key=42}");
    }
}
