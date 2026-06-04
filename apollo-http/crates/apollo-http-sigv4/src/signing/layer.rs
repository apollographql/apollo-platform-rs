use std::sync::Arc;
use std::time::SystemTime;

use apollo_http_client::{HttpClientConfig, HttpClientError};
use aws_sigv4::http_request::PayloadChecksumKind;
use aws_smithy_async::time::{SharedTimeSource, SystemTimeSource};
use aws_types::region::Region;
use tower::Layer;

use super::service::SigV4SigningService;
use crate::config::SigV4Config;
use crate::credentials::AwsCredentialsProvider;

/// Tower [`Layer`] that signs outbound HTTP requests with AWS SigV4.
///
/// The layer drains the request body, hashes it, signs the canonical request,
/// and forwards the buffered bytes to the inner service. Requests whose body
/// can't self-report a size (`Body::size_hint().exact()` is `None`) are
/// rejected — SigV4 needs the body size upfront.
///
/// Payload behaviour by AWS service name:
///
/// - `vpc-lattice-svcs` — the body is treated as an unsigned payload; no
///   payload-hash header is added.
/// - `appsync`, `s3` — an `x-amz-content-sha256` header is added with the
///   SHA-256 of the body.
/// - any other value — no payload-hash header is added.
///
/// # Layer placement
///
/// `SigV4SigningLayer` **must** be the innermost middleware in the Tower
/// stack. The signature covers the request method, URI, headers, and body
/// bytes that will be sent on the wire — any header or body modification
/// applied after signing invalidates the signature.
///
/// In particular, body compression must be applied **outside** (above) this
/// layer, so the signature covers the compressed bytes.
///
/// # Example
///
/// ```rust,no_run
/// use apollo_configuration::parse_yaml;
/// use apollo_http_client::{HttpClient, HttpClientConfig};
/// use apollo_http_sigv4::{SigV4Config, SigV4SigningLayer};
/// use tower::ServiceBuilder;
///
/// # async fn example() -> Result<(), Box<dyn std::error::Error>> {
/// let config: SigV4Config = parse_yaml(
///     r#"
///     region: us-east-1
///     service_name: appsync
///     credentials:
///       hardcoded:
///         access_key_id: AKIDEXAMPLE
///         secret_access_key: wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY
///     "#,
///     &Default::default(),
/// )?;
///
/// let http_client = HttpClient::new(&HttpClientConfig::default())?;
/// let sigv4 = SigV4SigningLayer::new(&config, &HttpClientConfig::default()).await?;
///
/// // Body compression (for example `tower_http::compression::CompressionLayer`)
/// // must be added as an outer layer so the signature covers the compressed
/// // bytes. `sigv4` itself must wrap the HTTP client directly.
/// let _signed_client = ServiceBuilder::new()
///     .layer(sigv4)
///     .service(http_client);
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct SigV4SigningLayer {
    inner: Arc<LayerState>,
}

#[derive(Debug)]
pub(super) struct LayerState {
    pub(super) provider: AwsCredentialsProvider,
    pub(super) region: String,
    pub(super) service_name: String,
    pub(super) payload_checksum_kind: PayloadChecksumKind,
    pub(super) use_unsigned_payload: bool,
    pub(super) time_source: SharedTimeSource,
}

impl SigV4SigningLayer {
    /// Builds the signing layer from configuration.
    ///
    /// `credential_http_config` configures the HTTP client used for
    /// credential-resolution traffic (STS, IMDS, SSO). It is unused when
    /// `config.credentials` is [`Credentials::Hardcoded`].
    ///
    /// # Errors
    ///
    /// Returns the underlying [`HttpClientError`] if the credential-resolution
    /// HTTP client cannot be constructed.
    ///
    /// [`Credentials::Hardcoded`]: crate::Credentials::Hardcoded
    pub async fn new(
        config: &SigV4Config,
        credential_http_config: &HttpClientConfig,
    ) -> Result<Self, HttpClientError> {
        Self::build(
            config,
            credential_http_config,
            SharedTimeSource::new(SystemTimeSource::new()),
        )
        .await
    }

    /// Builds the signing layer with a fixed signing time. Intended for
    /// deterministic tests that assert exact `Authorization` header values.
    #[doc(hidden)]
    pub async fn with_fixed_time(
        config: &SigV4Config,
        credential_http_config: &HttpClientConfig,
        time: SystemTime,
    ) -> Result<Self, HttpClientError> {
        Self::build(
            config,
            credential_http_config,
            SharedTimeSource::new(FixedTime(time)),
        )
        .await
    }

    async fn build(
        config: &SigV4Config,
        credential_http_config: &HttpClientConfig,
        time_source: SharedTimeSource,
    ) -> Result<Self, HttpClientError> {
        let region = Region::new(config.region.clone());
        let provider =
            AwsCredentialsProvider::new(&config.credentials, region, credential_http_config)
                .await?;
        Ok(Self::from_parts(
            provider,
            config.region.clone(),
            config.service_name.clone(),
            time_source,
        ))
    }

    pub(super) fn from_parts(
        provider: AwsCredentialsProvider,
        region: String,
        service_name: String,
        time_source: SharedTimeSource,
    ) -> Self {
        let (payload_checksum_kind, use_unsigned_payload) =
            payload_settings_for_service(&service_name);
        Self {
            inner: Arc::new(LayerState {
                provider,
                region,
                service_name,
                payload_checksum_kind,
                use_unsigned_payload,
                time_source,
            }),
        }
    }
}

impl<S> Layer<S> for SigV4SigningLayer {
    type Service = SigV4SigningService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        SigV4SigningService::new(inner, self.inner.clone())
    }
}

/// Returns the `(PayloadChecksumKind, use_unsigned_payload)` pair for an AWS
/// service name.
fn payload_settings_for_service(service_name: &str) -> (PayloadChecksumKind, bool) {
    match service_name {
        "vpc-lattice-svcs" => (PayloadChecksumKind::NoHeader, true),
        "appsync" | "s3" => (PayloadChecksumKind::XAmzSha256, false),
        _ => (PayloadChecksumKind::NoHeader, false),
    }
}

/// A [`TimeSource`](aws_smithy_async::time::TimeSource) that always returns a
/// fixed instant. Used by [`SigV4SigningLayer::with_fixed_time`] to make
/// signing deterministic in tests.
#[derive(Clone, Debug)]
pub(crate) struct FixedTime(pub(crate) SystemTime);

impl aws_smithy_async::time::TimeSource for FixedTime {
    fn now(&self) -> SystemTime {
        self.0
    }
}
