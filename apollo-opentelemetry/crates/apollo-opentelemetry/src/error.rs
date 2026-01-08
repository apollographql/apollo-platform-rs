//! Error types for telemetry operations.

use apollo_errors::Error;
use apollo_errors::miette::{self, Diagnostic};

/// Errors that can occur during telemetry initialization.
#[derive(Debug, Error, Diagnostic)]
pub enum InitError {
    /// Failed to create the tracer provider.
    #[error("Failed to create tracer provider: {reason}")]
    #[diagnostic(
        code(telemetry::init::tracer_provider),
        help("Check your tracing configuration and exporter settings")
    )]
    TracerProvider {
        /// The reason for the failure.
        #[extension]
        reason: String,
    },

    /// Failed to create the meter provider.
    #[error("Failed to create meter provider: {reason}")]
    #[diagnostic(
        code(telemetry::init::meter_provider),
        help("Check your metrics configuration and exporter settings")
    )]
    MeterProvider {
        /// The reason for the failure.
        #[extension]
        reason: String,
    },

    /// Failed to create the logger provider.
    #[error("Failed to create logger provider: {reason}")]
    #[diagnostic(
        code(telemetry::init::logger_provider),
        help("Check your logging configuration and exporter settings")
    )]
    LoggerProvider {
        /// The reason for the failure.
        #[extension]
        reason: String,
    },

    /// Failed to initialize an exporter.
    #[error("Failed to initialize {exporter} exporter: {reason}")]
    #[diagnostic(
        code(telemetry::init::exporter),
        help("Verify the exporter configuration and network connectivity")
    )]
    Exporter {
        /// The name of the exporter that failed.
        #[extension]
        exporter: String,

        /// The reason for the failure.
        #[extension]
        reason: String,
    },

    /// Failed to set up a logging/tracing bridge.
    #[error("Failed to set up {bridge} bridge: {reason}")]
    #[diagnostic(
        code(telemetry::init::bridge),
        help("Ensure no other logger or tracing subscriber is already installed")
    )]
    Bridge {
        /// The name of the bridge that failed (log, tracing).
        #[extension]
        bridge: String,

        /// The reason for the failure.
        #[extension]
        reason: String,
    },
}

/// Errors that can occur during telemetry export.
#[derive(Debug, Error, Diagnostic)]
pub enum ExportError {
    /// Failed to connect to the export endpoint.
    #[error("Failed to connect to {endpoint}: {reason}")]
    #[diagnostic(
        code(telemetry::export::connection),
        help("Check network connectivity and endpoint URL")
    )]
    #[http_status(503)]
    Connection {
        /// The endpoint that failed to connect.
        #[extension]
        endpoint: String,

        /// The reason for the failure.
        #[extension]
        reason: String,
    },

    /// Authentication failed with the export endpoint.
    #[error("Authentication failed for {endpoint}: {reason}")]
    #[diagnostic(
        code(telemetry::export::auth),
        help("Verify your API key or authentication credentials")
    )]
    #[http_status(401)]
    Authentication {
        /// The endpoint where authentication failed.
        #[extension]
        endpoint: String,

        /// The reason for the failure.
        #[extension]
        reason: String,
    },

    /// Export operation timed out.
    #[error("Export to {endpoint} timed out after {timeout_ms}ms")]
    #[diagnostic(
        code(telemetry::export::timeout),
        help("Consider increasing the export timeout or check network latency")
    )]
    #[http_status(504)]
    Timeout {
        /// The endpoint that timed out.
        #[extension]
        endpoint: String,

        /// The timeout duration in milliseconds.
        #[extension]
        timeout_ms: u64,
    },

    /// Export was rejected by the endpoint.
    #[error("Export rejected by {endpoint}: {reason}")]
    #[diagnostic(
        code(telemetry::export::rejected),
        help("Check the telemetry data format and endpoint compatibility")
    )]
    #[http_status(400)]
    Rejected {
        /// The endpoint that rejected the export.
        #[extension]
        endpoint: String,

        /// The reason for rejection.
        #[extension]
        reason: String,
    },
}

/// Errors related to telemetry configuration.
#[derive(Debug, Error, Diagnostic)]
pub enum ConfigError {
    /// Required exporter configuration is missing.
    #[error("Missing configuration for {exporter} exporter: {field}")]
    #[diagnostic(
        code(telemetry::config::missing),
        help("Add the required field to your telemetry configuration")
    )]
    #[http_status(400)]
    MissingField {
        /// The exporter that is missing configuration.
        #[extension]
        exporter: String,

        /// The name of the missing field.
        #[extension]
        field: String,
    },

    /// Invalid configuration value.
    #[error("Invalid value for {field}: {reason}")]
    #[diagnostic(
        code(telemetry::config::invalid),
        help("Check the configuration documentation for valid values")
    )]
    #[http_status(400)]
    InvalidValue {
        /// The field with an invalid value.
        #[extension]
        field: String,

        /// The reason the value is invalid.
        #[extension]
        reason: String,
    },

    /// Exporter is not configured but referenced.
    #[error("Exporter '{exporter}' is referenced but not configured")]
    #[diagnostic(
        code(telemetry::config::exporter_not_configured),
        help("Add configuration for the exporter in the 'exporters' section")
    )]
    #[http_status(400)]
    ExporterNotConfigured {
        /// The name of the unconfigured exporter.
        #[extension]
        exporter: String,
    },
}

/// Errors that can occur during telemetry shutdown.
#[derive(Debug, Error, Diagnostic)]
pub enum ShutdownError {
    /// Failed to flush pending telemetry data.
    #[error("Failed to flush {signal_type} data: {reason}")]
    #[diagnostic(
        code(telemetry::shutdown::flush),
        help("Some telemetry data may have been lost")
    )]
    Flush {
        /// The type of signal that failed to flush (traces, metrics, logs).
        #[extension]
        signal_type: String,

        /// The reason for the failure.
        #[extension]
        reason: String,
    },

    /// Shutdown timed out waiting for pending exports.
    #[error("Shutdown timed out after {timeout_ms}ms")]
    #[diagnostic(
        code(telemetry::shutdown::timeout),
        help("Some telemetry data may have been lost; consider increasing shutdown timeout")
    )]
    Timeout {
        /// The timeout duration in milliseconds.
        #[extension]
        timeout_ms: u64,
    },
}
