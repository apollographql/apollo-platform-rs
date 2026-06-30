use std::sync::Arc;
use std::time::SystemTime;

use apollo_http_client::HttpClient;
use aws_sigv4::http_request::PayloadChecksumKind;
use aws_smithy_async::time::{SharedTimeSource, SystemTimeSource};
use aws_types::region::Region;
use tower::Layer;

use super::service::SigV4SigningService;
use crate::config::SigV4Config;
use crate::credentials::AwsCredentialsProvider;

/// Tower [`Layer`] that signs outbound HTTP requests with AWS SigV4.
///
/// Signing mode is determined by [`SigV4Config::body_signing`]:
///
/// - **[`BodySigning::Buffered`]** (default) — drain the body, hash it, sign
///   the hash, and forward the bytes unchanged. Works with all providers.
/// - **[`BodySigning::Chunked`]** — sign the request with
///   `STREAMING-AWS4-HMAC-SHA256-PAYLOAD` and re-frame the body as
///   per-chunk-signed segments. The body bytes are never held in memory in
///   full. Only Amazon S3 and MinIO support this wire format at time of
///   writing; requires `service_name: s3`.
///
/// Both modes require the exact body size before the request is sent
/// (`Body::size_hint().exact()` must be `Some`). Requests with an unknown
/// body size are rejected.
///
/// Payload behaviour by AWS service name:
///
/// - `vpc-lattice-svcs` — the body is treated as an unsigned payload; no
///   payload-hash header is added.
/// - `appsync` — an `x-amz-content-sha256` header is added with the SHA-256
///   of the body.
/// - `s3` (buffered) — an `x-amz-content-sha256` header is added with the
///   SHA-256 of the body.
/// - `s3` (chunked) — `x-amz-content-sha256: STREAMING-AWS4-HMAC-SHA256-PAYLOAD`.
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
/// let sigv4 = SigV4SigningLayer::new(&config, http_client.clone()).await;
///
/// // Compression must be the outermost layer so the signature covers the
/// // compressed bytes. `sigv4` wraps the HTTP client directly.
/// # let compression_layer = tower::layer::util::Identity::new();
/// let _signed_client = ServiceBuilder::new()
///     .layer(compression_layer) // outer: compresses before signing
///     .layer(sigv4)              // inner: signs the (compressed) bytes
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
    /// `Some` when chunked signing is enabled, with `(buffered_threshold, chunk_size)`.
    pub(super) chunked: Option<(u64, usize)>,
}

impl SigV4SigningLayer {
    /// Builds the signing layer from configuration.
    ///
    /// `credential_http_client` routes credential-resolution traffic (STS,
    /// IMDS, SSO) through the caller's HTTP client. It is unused when
    /// `config.credentials` is [`Credentials::Hardcoded`].
    ///
    /// [`Credentials::Hardcoded`]: crate::Credentials::Hardcoded
    pub async fn new(config: &SigV4Config, credential_http_client: HttpClient) -> Self {
        Self::build(
            config,
            credential_http_client,
            SharedTimeSource::new(SystemTimeSource::new()),
        )
        .await
    }

    /// Builds the signing layer with a fixed signing time. Intended for
    /// deterministic tests that assert exact `Authorization` header values.
    #[doc(hidden)]
    pub async fn with_fixed_time(
        config: &SigV4Config,
        credential_http_client: HttpClient,
        time: SystemTime,
    ) -> Self {
        Self::build(
            config,
            credential_http_client,
            SharedTimeSource::new(FixedTime(time)),
        )
        .await
    }

    async fn build(
        config: &SigV4Config,
        credential_http_client: HttpClient,
        time_source: SharedTimeSource,
    ) -> Self {
        let region = Region::new(config.region.clone());
        let provider =
            AwsCredentialsProvider::new(&config.credentials, region, credential_http_client).await;
        let chunked = match &config.body_signing {
            crate::config::BodySigning::Buffered => None,
            crate::config::BodySigning::Chunked(c) => {
                // Safe: config validation guarantees chunk_size <= usize::MAX.
                Some((c.threshold.as_u64(), c.chunk_size.as_u64() as usize))
            }
        };
        Self::from_parts(
            provider,
            config.region.clone(),
            config.service_name.clone(),
            time_source,
            chunked,
        )
    }

    pub(super) fn from_parts(
        provider: AwsCredentialsProvider,
        region: String,
        service_name: String,
        time_source: SharedTimeSource,
        chunked: Option<(u64, usize)>,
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
                chunked,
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
