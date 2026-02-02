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
