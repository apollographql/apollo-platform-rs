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

/// Default size threshold (1 MiB) above which the layer switches from
/// buffered to chunked signing.
pub const DEFAULT_BUFFERED_THRESHOLD: u64 = 1024 * 1024;

/// Default chunk size (64 KiB) used for chunked signing. Matches the AWS
/// SigV4-streaming recommended value.
pub const DEFAULT_CHUNK_SIZE: u64 = 64 * 1024;

/// Minimum chunk size (8 KiB) accepted at layer construction. AWS S3 rejects
/// smaller chunks.
pub const MIN_CHUNK_SIZE: u64 = 8 * 1024;

/// Tower [`Layer`] that signs outbound HTTP requests with AWS SigV4.
///
/// The layer auto-selects between two signing modes based on the request
/// body's reported size:
///
/// - **Buffered** (small bodies) — drain the body, hash it, sign the hash,
///   and forward the bytes unchanged.
/// - **Chunked** (large bodies) — sign the request with the
///   `STREAMING-AWS4-HMAC-SHA256-PAYLOAD` payload marker and re-frame the
///   body on the wire as a series of per-chunk-signed segments. The body
///   bytes are never held in memory in full.
///
/// The boundary between the two modes is set at construction time via
/// [`SigV4SigningLayer::with_thresholds`] (or [`DEFAULT_BUFFERED_THRESHOLD`]
/// for [`SigV4SigningLayer::new`]). Requests whose body can't self-report a
/// size (`Body::size_hint().exact()` is `None`) are rejected — SigV4
/// fundamentally needs the body size upfront.
///
/// Payload behaviour by AWS service name (buffered mode):
///
/// - `vpc-lattice-svcs` — the body is treated as an unsigned payload; no
///   payload-hash header is added.
/// - `appsync`, `s3` — an `x-amz-content-sha256` header is added with the
///   SHA-256 of the body.
/// - any other value — no payload-hash header is added.
///
/// In chunked mode all services use `STREAMING-AWS4-HMAC-SHA256-PAYLOAD`
/// regardless of the service name.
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
    pub(super) buffered_threshold: u64,
    pub(super) chunk_size: u64,
}

impl SigV4SigningLayer {
    /// Builds the signing layer from configuration. Buffered/chunked thresholds
    /// use [`DEFAULT_BUFFERED_THRESHOLD`] and [`DEFAULT_CHUNK_SIZE`].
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
        Self::with_thresholds(
            config,
            credential_http_config,
            DEFAULT_BUFFERED_THRESHOLD,
            DEFAULT_CHUNK_SIZE,
        )
        .await
    }

    /// Builds the signing layer with explicit buffered/chunked thresholds.
    ///
    /// `buffered_threshold` is the body-size boundary in bytes — at or below
    /// the threshold the layer uses buffered signing, above it the layer
    /// switches to chunked. `chunk_size` is the byte count used to partition
    /// the body in chunked mode and must be at least [`MIN_CHUNK_SIZE`] (8
    /// KiB) per the SigV4 chunked-upload spec.
    ///
    /// # Errors
    ///
    /// - [`HttpClientError`] if the credential-resolution HTTP client cannot
    ///   be constructed.
    ///
    /// # Panics
    ///
    /// Panics if `chunk_size < MIN_CHUNK_SIZE`.
    pub async fn with_thresholds(
        config: &SigV4Config,
        credential_http_config: &HttpClientConfig,
        buffered_threshold: u64,
        chunk_size: u64,
    ) -> Result<Self, HttpClientError> {
        Self::build(
            config,
            credential_http_config,
            SharedTimeSource::new(SystemTimeSource::new()),
            buffered_threshold,
            chunk_size,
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
        Self::with_fixed_time_and_thresholds(
            config,
            credential_http_config,
            time,
            DEFAULT_BUFFERED_THRESHOLD,
            DEFAULT_CHUNK_SIZE,
        )
        .await
    }

    /// Builds the signing layer with a fixed signing time and explicit
    /// buffered/chunked thresholds. Test-only.
    #[doc(hidden)]
    pub async fn with_fixed_time_and_thresholds(
        config: &SigV4Config,
        credential_http_config: &HttpClientConfig,
        time: SystemTime,
        buffered_threshold: u64,
        chunk_size: u64,
    ) -> Result<Self, HttpClientError> {
        Self::build(
            config,
            credential_http_config,
            SharedTimeSource::new(FixedTime(time)),
            buffered_threshold,
            chunk_size,
        )
        .await
    }

    async fn build(
        config: &SigV4Config,
        credential_http_config: &HttpClientConfig,
        time_source: SharedTimeSource,
        buffered_threshold: u64,
        chunk_size: u64,
    ) -> Result<Self, HttpClientError> {
        assert!(
            chunk_size >= MIN_CHUNK_SIZE,
            "chunk_size must be at least {MIN_CHUNK_SIZE} bytes per the SigV4 streaming spec",
        );
        let region = Region::new(config.region.clone());
        let provider =
            AwsCredentialsProvider::new(&config.credentials, region, credential_http_config)
                .await?;
        Ok(Self::from_parts(
            provider,
            config.region.clone(),
            config.service_name.clone(),
            time_source,
            buffered_threshold,
            chunk_size,
        ))
    }

    pub(super) fn from_parts(
        provider: AwsCredentialsProvider,
        region: String,
        service_name: String,
        time_source: SharedTimeSource,
        buffered_threshold: u64,
        chunk_size: u64,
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
                buffered_threshold,
                chunk_size,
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
