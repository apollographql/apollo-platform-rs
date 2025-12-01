//! Common test error types shared across test files

use apollo_errors::Error;

/// Simple error with just a message
#[derive(Error, Clone)]
#[allow(dead_code)]
pub enum SimpleError {
    #[error("Something went wrong")]
    #[diagnostic(code(test::simple))]
    Simple,

    #[error("Another error occurred")]
    #[diagnostic(code(test::another))]
    Another,
}

/// Error with extension fields
#[derive(Error, Clone)]
#[allow(dead_code)]
pub enum ErrorWithFields {
    #[error("Invalid port")]
    #[diagnostic(code(config::invalid_port))]
    InvalidPort {
        #[extension]
        port: u16,

        #[extension]
        config_file: String,
    },

    #[error("Missing configuration")]
    #[diagnostic(code(config::missing))]
    MissingConfig {
        #[extension]
        expected_path: String,
    },
}

/// Error with redaction strategies
#[derive(Error, Clone)]
#[allow(dead_code)]
pub enum ErrorWithRedaction {
    #[error("Auth failed")]
    #[diagnostic(code(auth::failed))]
    AuthFailed {
        #[extension]
        username: String,

        #[extension]
        #[redact(password)]
        password: String,
    },

    #[error("API key invalid")]
    #[diagnostic(code(auth::invalid_key))]
    InvalidApiKey {
        #[extension]
        #[redact(all)]
        api_key: String,
    },

    #[error("Connection failed")]
    #[diagnostic(code(network::connection_failed))]
    ConnectionFailed {
        #[extension]
        #[redact(url)]
        url: String,

        #[extension]
        #[redact(ip)]
        ip_address: String,
    },

    #[error("Email delivery failed")]
    #[diagnostic(code(email::delivery_failed))]
    EmailFailed {
        #[extension]
        #[redact(email)]
        email: String,
    },

    #[error("Debug info")]
    #[diagnostic(code(debug::info))]
    DebugInfo {
        #[extension]
        #[redact(skip)]
        sensitive_but_shown: String,
    },

    #[error("Payment failed")]
    #[diagnostic(code(payment::failed))]
    PaymentFailed {
        #[extension]
        #[redact(card)]
        card_number: String,
    },

    #[error("Invalid API key")]
    #[diagnostic(code(api::invalid_key))]
    InvalidKey {
        #[extension]
        #[redact(first4)]
        api_key: String,
    },

    #[error("Token expired")]
    #[diagnostic(code(auth::token_expired))]
    TokenExpired {
        #[extension]
        #[redact(last4)]
        token: String,
    },

    #[error("Session invalid")]
    #[diagnostic(code(auth::session_invalid))]
    SessionInvalid {
        #[extension]
        #[redact(fixed = 4)]
        session_id: String,
    },

    #[error("Request logged")]
    #[diagnostic(code(debug::request_logged))]
    RequestLogged {
        #[extension]
        request_id: String, // no redaction (none is default)
    },
}

/// Error with custom HTTP status codes
#[derive(Error, Clone)]
#[allow(dead_code)]
pub enum ErrorWithStatus {
    #[error("Resource not found")]
    #[diagnostic(code(resource::not_found))]
    #[http_status(404)]
    NotFound,

    #[error("Bad request")]
    #[diagnostic(code(request::bad))]
    #[http_status(400)]
    BadRequest,

    #[error("Service unavailable")]
    #[diagnostic(code(service::unavailable))]
    #[http_status(503)]
    ServiceUnavailable,

    #[error("Internal error")]
    #[diagnostic(code(internal::error))]
    InternalError, // Default 500
}

/// Error with help text
#[derive(Error, Clone)]
#[allow(dead_code)]
pub enum ErrorWithHelp {
    #[error("Configuration error")]
    #[diagnostic(code(config::error), help("Check your configuration file"))]
    ConfigError,
}

/// Error with code prefix
#[derive(Error, Clone)]
#[error_props(code_prefix = "APOLLO")]
#[allow(dead_code)]
pub enum PrefixedError {
    #[error("Graph validation failed")]
    #[diagnostic(code(graph::validation_failed))]
    ValidationFailed,

    #[error("Schema error")]
    #[diagnostic(code(schema::error))]
    SchemaError,
}

/// Simple validation error for use in related errors
#[derive(Error)]
#[allow(dead_code)]
pub enum ValidationError {
    #[error("Field '{field}' is required")]
    #[diagnostic(code(validation::required))]
    RequiredField {
        #[extension]
        field: String,
    },

    #[error("Field '{field}' has invalid format")]
    #[diagnostic(code(validation::invalid_format))]
    InvalidFormat {
        #[extension]
        field: String,
    },
}

/// Error with related diagnostics
#[derive(Error)]
#[allow(dead_code)]
pub enum ErrorWithRelated {
    #[error("Multiple validation errors occurred")]
    #[diagnostic(code(validation::multiple))]
    MultipleValidationErrors {
        #[related]
        errors: Vec<ValidationError>,
    },

    #[error("Request failed with errors")]
    #[diagnostic(code(request::failed))]
    RequestFailed {
        #[extension]
        request_id: String,

        #[related]
        validation_errors: Vec<ValidationError>,
    },
}

/// Inner error type for transparent variant testing
#[derive(Error, Clone)]
#[allow(dead_code)]
pub enum InnerError {
    #[error("Database connection failed")]
    #[diagnostic(code(db::connection_failed), help("Check your database credentials"))]
    #[http_status(503)]
    DatabaseError,

    #[error("Network timeout after {timeout_ms}ms")]
    #[diagnostic(code(network::timeout))]
    #[http_status(504)]
    NetworkTimeout {
        #[extension]
        timeout_ms: u64,
    },
}

/// Error with transparent variant that wraps InnerError
#[derive(Error, Clone)]
#[allow(dead_code)]
pub enum TransparentWrapperError {
    #[error("Application error")]
    #[diagnostic(code(app::error))]
    ApplicationError,

    #[error(transparent)]
    Inner(InnerError),
}

/// Simple struct error for testing
#[derive(Error, Clone)]
#[error("Simple struct error occurred")]
#[diagnostic(code(struct_test::simple))]
pub struct SimpleStructError;

/// Struct error with fields
#[derive(Error, Clone)]
#[error("Configuration error: invalid port {port}")]
#[diagnostic(code(struct_test::config_error), help("Check your configuration file"))]
#[http_status(400)]
pub struct ConfigStructError {
    #[extension]
    pub port: u16,

    #[extension]
    pub config_path: String,
}

/// Struct error with redaction
#[derive(Error, Clone)]
#[error("Authentication failed for user {username}")]
#[diagnostic(code(struct_test::auth_failed))]
pub struct AuthStructError {
    #[extension]
    pub username: String,

    #[extension]
    #[redact(password)]
    pub password: String,
}

/// Enum with transparent variant wrapping a struct error
#[derive(Error, Clone)]
#[allow(dead_code)]
pub enum TransparentToStructError {
    #[error("Direct enum error")]
    #[diagnostic(code(wrapper::direct))]
    Direct,

    #[error(transparent)]
    Config(ConfigStructError),

    #[error(transparent)]
    Simple(SimpleStructError),
}
