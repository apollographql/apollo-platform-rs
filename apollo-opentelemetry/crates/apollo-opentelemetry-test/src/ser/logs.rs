//! Serializable log types for snapshot testing.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::providers::CapturedLog;

/// A serializable representation of a log record for snapshot testing.
///
/// This structure captures the essential log information in a format
/// suitable for YAML serialization and human-readable diffs.
#[derive(Debug, Clone, Serialize)]
pub struct SerializableLog {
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

impl From<&CapturedLog> for SerializableLog {
    fn from(log: &CapturedLog) -> Self {
        Self {
            level: format!("{:?}", log.level),
            message: log.message.clone(),
            target: log.target.clone(),
            attributes: log.attributes.clone(),
        }
    }
}

impl From<CapturedLog> for SerializableLog {
    fn from(log: CapturedLog) -> Self {
        Self::from(&log)
    }
}
