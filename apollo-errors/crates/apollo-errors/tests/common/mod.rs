//! Common test error types shared across test files

use apollo_errors::Error;
use miette::Diagnostic;

/// Simple error with just a message
#[derive(Debug, Error, Diagnostic, Clone)]
#[allow(dead_code)]
pub enum SimpleError {
    #[error("Something went wrong")]
    #[diagnostic(code(TEST_SIMPLE))]
    Simple,

    #[error("Another error occurred")]
    #[diagnostic(code(TEST_ANOTHER))]
    Another,
}

/// Error with extension fields
#[derive(Debug, Error, Diagnostic, Clone)]
#[allow(dead_code)]
pub enum ErrorWithFields {
    #[error("Invalid port")]
    #[diagnostic(code(CONFIG_INVALID_PORT))]
    InvalidPort {
        #[extension]
        port: u16,

        #[extension]
        config_file: String,
    },

    #[error("Missing configuration")]
    #[diagnostic(code(CONFIG_MISSING))]
    MissingConfig {
        #[extension]
        expected_path: String,
    },
}

/// Error with custom HTTP status codes
#[derive(Debug, Error, Diagnostic, Clone)]
#[allow(dead_code)]
pub enum ErrorWithStatus {
    #[error("Resource not found")]
    #[diagnostic(code(RESOURCE_NOT_FOUND))]
    #[http_status(404)]
    NotFound,

    #[error("Bad request")]
    #[diagnostic(code(REQUEST_BAD))]
    #[http_status(400)]
    BadRequest,

    #[error("Service unavailable")]
    #[diagnostic(code(SERVICE_UNAVAILABLE))]
    #[http_status(503)]
    ServiceUnavailable,

    #[error("Internal error")]
    #[diagnostic(code(INTERNAL_ERROR))]
    InternalError, // Default 500
}

/// Error with help text, url, and severity
#[derive(Debug, Error, Diagnostic, Clone)]
#[allow(dead_code)]
pub enum ErrorWithHelp {
    #[error("Configuration error")]
    #[diagnostic(
        code(CONFIG_ERROR),
        help("Check your configuration file"),
        url("https://docs.example.com/errors/config"),
        severity(warning)
    )]
    ConfigError,
}

/// Inner error type for transparent variant testing
#[derive(Debug, Error, Diagnostic, Clone)]
#[allow(dead_code)]
pub enum InnerError {
    #[error("Database connection failed")]
    #[diagnostic(code(DB_CONNECTION_FAILED), help("Check your database credentials"))]
    #[http_status(503)]
    DatabaseError,

    #[error("Network timeout after {timeout_ms}ms")]
    #[diagnostic(code(NETWORK_TIMEOUT))]
    #[http_status(504)]
    NetworkTimeout {
        #[extension]
        timeout_ms: u64,
    },
}

/// Error with transparent variant that wraps InnerError
#[derive(Debug, Error, Diagnostic, Clone)]
#[allow(dead_code)]
pub enum TransparentWrapperError {
    #[error("Application error")]
    #[diagnostic(code(APP_ERROR))]
    ApplicationError,

    #[diagnostic(transparent)]
    Inner(InnerError),
}

/// Simple struct error for testing
#[derive(Debug, Error, Diagnostic, Clone)]
#[error("Simple struct error occurred")]
#[diagnostic(code(STRUCT_TEST_SIMPLE))]
pub struct SimpleStructError;

/// Struct error with fields
#[derive(Debug, Error, Diagnostic, Clone)]
#[error("Configuration error: invalid port {port}")]
#[diagnostic(code(STRUCT_TEST_CONFIG_ERROR), help("Check your configuration file"))]
#[http_status(400)]
pub struct ConfigStructError {
    #[extension]
    pub port: u16,

    #[extension]
    pub config_path: String,
}

/// Enum with transparent variant wrapping a struct error
#[derive(Debug, Error, Diagnostic, Clone)]
#[allow(dead_code)]
pub enum TransparentToStructError {
    #[error("Direct enum error")]
    #[diagnostic(code(WRAPPER_DIRECT))]
    Direct,

    #[diagnostic(transparent)]
    Config(ConfigStructError),

    #[diagnostic(transparent)]
    Simple(SimpleStructError),
}
