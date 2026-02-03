//! Error types for telemetry initialization.

use std::fmt;

/// Errors that can occur during telemetry initialization.
#[derive(Debug)]
pub enum InitError {
    /// Failed to create an exporter.
    Exporter {
        /// The name of the exporter that failed.
        exporter: String,
        /// The reason for the failure.
        reason: String,
    },
    /// Failed to create a processor.
    Processor {
        /// The name of the processor that failed.
        processor: String,
        /// The reason for the failure.
        reason: String,
    },
    /// Failed to set up a bridge (e.g., log or tracing bridge).
    Bridge {
        /// The name of the bridge that failed.
        bridge: String,
        /// The reason for the failure.
        reason: String,
    },
}

impl fmt::Display for InitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InitError::Exporter { exporter, reason } => {
                write!(f, "failed to create {exporter} exporter: {reason}")
            }
            InitError::Processor { processor, reason } => {
                write!(f, "failed to create {processor} processor: {reason}")
            }
            InitError::Bridge { bridge, reason } => {
                write!(f, "failed to set up {bridge} bridge: {reason}")
            }
        }
    }
}

impl std::error::Error for InitError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exporter_error_display() {
        let err = InitError::Exporter {
            exporter: "otlp_http".to_string(),
            reason: "connection failed".to_string(),
        };
        let display = format!("{}", err);
        assert!(display.contains("otlp_http"));
        assert!(display.contains("connection failed"));
    }

    #[test]
    fn processor_error_display() {
        let err = InitError::Processor {
            processor: "batch".to_string(),
            reason: "invalid config".to_string(),
        };
        let display = format!("{}", err);
        assert!(display.contains("batch"));
        assert!(display.contains("invalid config"));
    }

    #[test]
    fn bridge_error_display() {
        let err = InitError::Bridge {
            bridge: "tracing".to_string(),
            reason: "already initialized".to_string(),
        };
        let display = format!("{}", err);
        assert!(display.contains("tracing"));
        assert!(display.contains("already initialized"));
    }

    #[test]
    fn error_is_debug() {
        let err = InitError::Exporter {
            exporter: "test".to_string(),
            reason: "test reason".to_string(),
        };
        let debug = format!("{:?}", err);
        assert!(debug.contains("Exporter"));
    }
}
