use apollo_errors::Error;
use apollo_errors::miette;
use aws_credential_types::provider::error::CredentialsError;
use aws_sigv4::http_request::SigningError;
use aws_sigv4::sign::v4::signing_params::BuildError as SigningParamsBuildError;
use tower::BoxError;

/// Errors produced by the SigV4 signing layer.
#[derive(Debug, Error, miette::Diagnostic)]
#[non_exhaustive]
pub enum SigV4SigningError {
    /// AWS credentials could not be resolved.
    #[error("failed to resolve AWS credentials")]
    #[diagnostic(code(sigv4::credential_error))]
    Credential {
        /// The underlying error.
        #[source]
        source: CredentialsError,
    },

    /// The request could not be signed.
    #[error("failed to sign request")]
    #[diagnostic(code(sigv4::signing_error))]
    Signing {
        /// The underlying error.
        #[source]
        source: SigningError,
    },

    /// The signing parameters could not be assembled.
    #[error("failed to build SigV4 signing parameters")]
    #[diagnostic(code(sigv4::signing_params_invalid))]
    SigningParams {
        /// The underlying error.
        #[source]
        source: SigningParamsBuildError,
    },

    /// The request body could not be read during signing.
    #[error("failed to read request body for signing")]
    #[diagnostic(code(sigv4::body_read_error))]
    BodyRead {
        /// The underlying error.
        #[source]
        source: BoxError,
    },

    /// The request URI is missing information required for SigV4 signing.
    ///
    /// SigV4 requires an absolute URI with both a `scheme` and an `authority`.
    /// Use a fully-qualified URL (e.g. `https://bucket.s3.us-east-1.amazonaws.com/key`).
    #[error("request URI is missing the {component} required for SigV4 signing")]
    #[diagnostic(code(sigv4::invalid_request_uri))]
    InvalidRequestUri {
        /// The URI component that was missing (`"scheme"` or `"authority"`).
        component: &'static str,
    },

    /// A request header has a non-ASCII value and cannot be signed.
    ///
    /// SigV4 covers headers in the signature, so every signed header value
    /// must be representable as ASCII. Remove or replace the offending header
    /// before signing.
    #[error("header `{header_name}` has a non-ASCII value and cannot be signed")]
    #[diagnostic(code(sigv4::non_ascii_header_value))]
    NonAsciiHeaderValue {
        /// The name of the header with the non-ASCII value.
        header_name: String,
    },

    /// The request body does not report its exact size.
    ///
    /// SigV4 requires the body size before the request is sent. Supply a body
    /// whose `size_hint().exact()` returns `Some`.
    #[error("request body must report a known size for SigV4 signing")]
    #[diagnostic(code(sigv4::unknown_body_size))]
    UnknownBodySize,
}
