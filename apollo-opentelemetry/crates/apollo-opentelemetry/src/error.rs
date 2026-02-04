//! Error types for telemetry initialization.

use apollo_errors::Error;
use miette::Diagnostic;

/// Errors that can occur during telemetry initialization.
#[derive(Debug, Error, Diagnostic)]
pub enum InitError {
    /// Failed to create an exporter.
    #[error("failed to create {exporter} exporter: {reason}")]
    #[diagnostic(code(telemetry::exporter))]
    Exporter {
        #[extension]
        exporter: String,
        #[extension]
        reason: String,
    },

    /// Failed to create a processor.
    #[error("failed to create {processor} processor: {reason}")]
    #[diagnostic(code(telemetry::processor))]
    Processor {
        #[extension]
        processor: String,
        #[extension]
        reason: String,
    },

    /// Failed to set up a bridge (e.g., log or tracing bridge).
    #[error("failed to set up {bridge} bridge: {reason}")]
    #[diagnostic(code(telemetry::bridge))]
    Bridge {
        #[extension]
        bridge: String,
        #[extension]
        reason: String,
    },
}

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
