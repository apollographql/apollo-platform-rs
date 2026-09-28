use std::sync::Arc;
use std::time::SystemTime;

use apollo_http_client::HttpClient;
use aws_sigv4::http_request::PayloadChecksumKind;
use aws_smithy_async::time::{SharedTimeSource, SystemTimeSource};
use aws_types::region::Region;
use tower::Layer;

use super::instruments::Instruments;
use super::service::SigV4SigningService;
use crate::config::SigV4Config;
use crate::credentials::AwsCredentialsProvider;

/// Tower [`Layer`] that signs outbound HTTP requests with AWS SigV4.
///
/// Build it from a [`SigV4Config`] and an [`HttpClient`], then wrap your HTTP
/// client with it using [`tower::ServiceBuilder`].
///
/// # Layer placement
///
/// Place `SigV4SigningLayer` as the innermost middleware in the Tower stack.
/// The signature covers the request method, URI, headers, and body bytes that
/// will be sent on the wire — any modification applied after signing
/// invalidates it. Apply body compression in an outer layer so the signature
/// covers the compressed bytes.
///
/// # Examples
///
/// ```rust,no_run
/// use apollo_http_client::{HttpClient, HttpClientConfig};
/// use apollo_http_sigv4::{SigV4Config, SigV4SigningLayer};
/// use tower::ServiceBuilder;
///
/// # async fn example() -> Result<(), Box<dyn std::error::Error>> {
/// let parser = apollo_configuration::ConfigParser::<SigV4Config>::builder().build()?;
/// let config = parser.parse_yaml(
///     r#"
///     region: us-east-1
///     service_name: appsync
///     credentials:
///       hardcoded:
///         access_key_id: AKIDEXAMPLE
///         secret_access_key: wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY
///     "#,
/// )?;
///
/// let http_client = HttpClient::new(&HttpClientConfig::default())?;
/// let sigv4 = SigV4SigningLayer::new(&config, http_client.clone()).await;
///
/// # let compression_layer = tower::layer::util::Identity::new();
/// let _signed_client = ServiceBuilder::new()
///     .layer(compression_layer) // outer: applied before signing
///     .layer(sigv4)              // inner: signs the request
///     .service(http_client);
/// # Ok(())
/// # }
/// ```
///
/// # Signing modes
///
/// The `body_signing` field of [`SigV4Config`] selects how the body is signed.
/// The default is **buffered**: the body is drained, hashed, and forwarded
/// unchanged. This works with all providers and requires no additional
/// configuration.
///
/// For large S3 uploads, **chunked** mode signs with
/// `STREAMING-AWS4-HMAC-SHA256-PAYLOAD`, re-framing the body as per-chunk-signed
/// segments and streaming bytes without full materialisation. Only Amazon S3
/// and MinIO support this wire format; requires `service_name: s3`. Chunked
/// mode sets three additional headers: `Content-Encoding: aws-chunked`,
/// `x-amz-decoded-content-length` (the original unframed byte count), and
/// `Content-Length` (the framed wire size including per-chunk metadata).
///
/// ```yaml
/// region: us-east-1
/// service_name: s3
/// credentials:
///   default_chain: {}
/// body_signing:
///   chunked:
///     threshold: "4 MiB"   # bodies larger than this are streamed as chunks
///     chunk_size: "256 KiB" # size of each signed chunk
/// ```
///
/// Both modes require the exact body size to be known before sending. Supply a
/// body whose `size_hint().exact()` returns `Some`.
///
/// # Payload headers by service
///
/// - `vpc-lattice-svcs` — body signed as an unsigned payload (no
///   `x-amz-content-sha256` header).
/// - `appsync` — `x-amz-content-sha256` set to the SHA-256 of the body.
/// - `s3` (buffered) — `x-amz-content-sha256` set to the SHA-256 of the body.
/// - `s3` (chunked) — `x-amz-content-sha256: STREAMING-AWS4-HMAC-SHA256-PAYLOAD`.
/// - any other value — no payload-hash header.
///
/// # Observability
///
/// Each signing attempt emits:
///
/// - **Span** `apollo.sigv4.signing` — carries `apollo.sigv4.signing.service` and `cloud.region`.
/// - **Counter** `apollo.sigv4.signing.requests` (unit: `{request}`) — carries
///   `apollo.sigv4.signing.service`.
///
/// Failed attempts set `error.type` on both signals: `credential_error` for credential
/// resolution failures, `signing_error` for all other failures.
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
    pub(super) instruments: Instruments,
}

impl SigV4SigningLayer {
    /// Builds the signing layer from configuration.
    ///
    /// `credential_http_client` routes credential-resolution traffic (STS,
    /// IMDS, SSO) for dynamic credential sources
    /// ([`Credentials::DefaultChain`], [`Credentials::AssumeRole`]).
    ///
    /// [`Credentials::DefaultChain`]: crate::Credentials::DefaultChain
    /// [`Credentials::AssumeRole`]: crate::Credentials::AssumeRole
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
                instruments: Instruments::new(),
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
