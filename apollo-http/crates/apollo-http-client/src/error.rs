use apollo_errors::Error;
use apollo_errors::miette;
use tower::BoxError;

/// Errors produced by the HTTP client.
#[non_exhaustive]
#[derive(Debug, Error, miette::Diagnostic)]
pub enum HttpClientError {
    /// The HTTP client could not be constructed.
    #[error("failed to build HTTP client")]
    #[diagnostic(code(http_client::build_failed))]
    Build {
        /// The underlying error.
        #[source]
        source: rustls::Error,
    },

    /// The request URI could not be constructed from its components.
    #[error("invalid request URI")]
    #[diagnostic(code(http_client::invalid_uri))]
    InvalidUri {
        /// The underlying error.
        #[source]
        source: http::Error,
    },

    /// The connection timed out before being established.
    #[error("connection timed out")]
    #[diagnostic(code(http_client::connection_timeout))]
    ConnectionTimeout,

    /// A TCP or TLS transport error.
    #[error("transport error")]
    #[diagnostic(code(http_client::transport_error))]
    Transport {
        /// The underlying error.
        #[source]
        source: BoxError,
    },

    /// The HTTP/1.1 or HTTP/2 handshake failed.
    #[error("HTTP handshake failed")]
    #[diagnostic(code(http_client::handshake_failed))]
    Handshake {
        /// The underlying error.
        #[source]
        source: hyper::Error,
    },

    /// Sending or receiving the HTTP request failed.
    #[error("HTTP request failed")]
    #[diagnostic(code(http_client::request_failed))]
    Request {
        /// The underlying error.
        #[source]
        source: hyper::Error,
    },

    /// The proxy returned a non-200 response to a CONNECT request.
    #[error("proxy CONNECT rejected with status {status}")]
    #[diagnostic(code(http_client::proxy_connect_rejected))]
    ProxyTunnel {
        /// The HTTP status code returned by the proxy.
        status: http::StatusCode,
    },

    /// The configuration failed validation.
    ///
    /// `apollo_configuration::parse_yaml` runs validation before returning, so
    /// this only fires when the config reached [`HttpClient::new`] through a
    /// path that bypassed it.
    ///
    /// [`HttpClient::new`]: crate::HttpClient::new
    #[error("invalid HTTP client configuration")]
    #[diagnostic(code(http_client::invalid_config))]
    InvalidConfig {
        /// The collected validation errors.
        #[source]
        source: apollo_configuration::ValidationErrors,
    },

    /// A `unix://` URI's authority could not be hex-decoded into a socket path.
    #[cfg(unix)]
    #[error("invalid Unix socket path in URI authority")]
    #[diagnostic(code(http_client::invalid_unix_socket_path))]
    InvalidUnixSocketPath {
        /// The underlying decoding error.
        #[source]
        source: hex::FromHexError,
    },

    /// A `unix://` URI's authority decoded to bytes that are not valid UTF-8.
    ///
    /// Non-UTF-8 socket paths are not supported.
    #[cfg(unix)]
    #[error("Unix socket path is not valid UTF-8")]
    #[diagnostic(code(http_client::non_utf8_unix_socket_path))]
    NonUtf8UnixSocketPath {
        /// The underlying UTF-8 decoding error.
        #[source]
        source: std::string::FromUtf8Error,
    },
}
