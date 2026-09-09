use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use aws_credential_types::Credentials as AwsCredentials;
use aws_credential_types::provider::ProvideCredentials;
use aws_sigv4::http_request::{SignableBody, SignableRequest, SigningSettings, sign as sigv4_sign};
use aws_smithy_runtime_api::client::identity::Identity;
use bytes::Bytes;
use http::Request;
use http_body::Body;
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt as _, Full};
use tower::{BoxError, Service};

use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::metrics::AddValueGuard;
use apollo_opentelemetry::tower::TracedFutureExt as _;
use opentelemetry::trace::{SpanBuilder, TraceContextExt as _};
use opentelemetry::{Context as OtelContext, KeyValue};

use super::build_v4_signing_params;
use super::chunked::{ChunkedBody, ChunkedBodyConfig, framed_content_length};
use super::error::SigV4SigningError;
use super::instruments::{
    ATTR_ERROR, ATTR_REGION, ATTR_SERVICE, ERROR_TYPE_CREDENTIAL, ERROR_TYPE_SIGNING, SPAN_NAME,
};
use super::layer::LayerState;

/// Body type the layer forwards to its inner service. Matches
/// [`apollo_http_client::HttpBody`] so the signing layer composes directly
/// with `apollo_http_client::HttpClient` and any other `Service<Request<BoxBody<Bytes, BoxError>>>`.
pub(super) type HttpBody = BoxBody<Bytes, BoxError>;

/// Tower [`Service`] that signs requests with AWS SigV4 and forwards the
/// signed request to the inner service. See [`SigV4SigningLayer`](super::SigV4SigningLayer)
/// for signing mode selection and layer-ordering constraints.
pub struct SigV4SigningService<S> {
    inner: S,
    state: Arc<LayerState>,
}

impl<S: Clone> Clone for SigV4SigningService<S> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            state: self.state.clone(),
        }
    }
}

impl<S: std::fmt::Debug> std::fmt::Debug for SigV4SigningService<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SigV4SigningService")
            .field("inner", &self.inner)
            .field("region", &self.state.region)
            .field("service_name", &self.state.service_name)
            .finish()
    }
}

impl<S> SigV4SigningService<S> {
    pub(super) fn new(inner: S, state: Arc<LayerState>) -> Self {
        Self { inner, state }
    }
}

impl<S, B> Service<Request<B>> for SigV4SigningService<S>
where
    S: Service<Request<HttpBody>> + Clone + Send + Unpin + 'static,
    S::Future: Send + 'static,
    S::Error: Into<BoxError> + Send + 'static,
    S::Response: Send + 'static,
    B: Body<Data = Bytes> + Send + Sync + Unpin + 'static,
    B::Error: Into<BoxError> + Send + Sync + 'static,
{
    type Response = S::Response;
    type Error = BoxError;
    type Future = SignAndDispatch<S>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx).map_err(Into::into)
    }

    fn call(&mut self, req: Request<B>) -> Self::Future {
        // Clone the inner service to move into the future; the just-readied
        // clone is exchanged with a not-ready replica, per Tower convention.
        let not_ready_replica = self.inner.clone();
        let inner = std::mem::replace(&mut self.inner, not_ready_replica);
        let state = self.state.clone();
        let (parts, body) = req.into_parts();

        let service_name = state.service_name.clone();
        let region = state.region.clone();
        let sign_fut: SignFuture = Box::pin(
            async move {
                // For buffered signing, the counter fires when this guard drops at
                // the end of the async block. For chunked signing, the guard is
                // moved into ChunkedBody so the metric fires when the body finishes
                // streaming, not when signing setup completes.
                let mut counter_guard: Option<AddValueGuard<u64>> =
                    Some(state.instruments.start(&state.service_name));

                let typed: Result<Request<HttpBody>, SigV4SigningError> = async {
                    // SigV4 needs an absolute URI: the scheme and authority feed into
                    // the canonical `host` covered by the signature. Reject early —
                    // aws-sigv4 panics on a missing authority rather than returning
                    // an error.
                    if parts.uri.scheme().is_none() {
                        return Err(SigV4SigningError::InvalidRequestUri {
                            component: "scheme",
                        });
                    }
                    if parts.uri.authority().is_none() {
                        return Err(SigV4SigningError::InvalidRequestUri {
                            component: "authority",
                        });
                    }

                    // Both signing modes require knowing the exact body size before
                    // sending. In buffered mode the whole body is hashed; in chunked
                    // mode `x-amz-decoded-content-length` and the framed
                    // `Content-Length` must be set before the canonical request is
                    // signed. See `framed_content_length` for how the framed size is
                    // derived from the decoded size and `chunk_size`.
                    let body_size = body
                        .size_hint()
                        .exact()
                        .ok_or(SigV4SigningError::UnknownBodySize)?;

                    let creds = state
                        .provider
                        .provide_credentials()
                        .await
                        .map_err(|source| SigV4SigningError::Credential { source })?;
                    let signing_time = state.time_source.now();

                    let chunked_params = state.chunked.filter(|&(threshold, _)| {
                        !state.use_unsigned_payload && body_size > threshold
                    });

                    if let Some((_, chunk_size)) = chunked_params {
                        let guard = counter_guard.take().unwrap();
                        match chunked_sign(
                            parts,
                            body,
                            &state,
                            ChunkedSignParams {
                                body_size,
                                chunk_size,
                                creds,
                                signing_time,
                                counter_guard: guard,
                            },
                        ) {
                            Ok(req) => Ok(req),
                            Err((e, guard)) => {
                                counter_guard = Some(guard);
                                Err(e)
                            }
                        }
                    } else {
                        buffered_sign(parts, body, &state, creds, signing_time).await
                    }
                }
                .await;

                if let Err(ref e) = typed {
                    let error_type = match e {
                        SigV4SigningError::Credential { .. } => ERROR_TYPE_CREDENTIAL,
                        _ => ERROR_TYPE_SIGNING,
                    };
                    OtelContext::current()
                        .span()
                        .set_attribute(KeyValue::new(ATTR_ERROR, error_type));
                    if let Some(ref mut guard) = counter_guard {
                        guard.set(KeyValue::new(ATTR_ERROR, error_type));
                    }
                }
                typed.map_err(Into::into)
            }
            .traced(
                default_instrumentation_scope!(),
                SpanBuilder::from_name(SPAN_NAME).with_attributes([
                    KeyValue::new(ATTR_SERVICE, service_name),
                    KeyValue::new(ATTR_REGION, region),
                ]),
            ),
        );

        SignAndDispatch {
            state: DispatchState::Signing { sign_fut, inner },
        }
    }
}

/// Boxed future for the async signing work — drains the body, resolves
/// credentials, computes the signature, and returns a ready-to-dispatch
/// signed request.
type SignFuture = Pin<Box<dyn Future<Output = Result<Request<HttpBody>, BoxError>> + Send>>;

/// Future returned by [`SigV4SigningService::call`].
//
// A concrete struct rather than an async block so that Rust can prove this
// future is `Send`. The auto-trait prover cannot verify that an async block
// holding `inner.call(req).await` is `Send` when the request type contains a
// `Box<dyn Trait>` — it introduces a universal lifetime `'0` over the
// dyn-object and then cannot match our `S::Future: Send` bound, which only
// covers `'static`. See https://github.com/rust-lang/rust/issues/64552.
pub struct SignAndDispatch<S>
where
    S: Service<Request<HttpBody>>,
{
    state: DispatchState<S>,
}

enum DispatchState<S>
where
    S: Service<Request<HttpBody>>,
{
    Signing { sign_fut: SignFuture, inner: S },
    Dispatching { dispatch_fut: Pin<Box<S::Future>> },
    Done,
}

impl<S> Future for SignAndDispatch<S>
where
    S: Service<Request<HttpBody>> + Unpin,
    S::Error: Into<BoxError>,
    S::Future: Send + 'static,
{
    type Output = Result<S::Response, BoxError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        loop {
            match &mut this.state {
                DispatchState::Signing { sign_fut, .. } => {
                    let signed_req = match sign_fut.as_mut().poll(cx) {
                        Poll::Pending => return Poll::Pending,
                        Poll::Ready(Ok(req)) => req,
                        Poll::Ready(Err(e)) => {
                            this.state = DispatchState::Done;
                            return Poll::Ready(Err(e));
                        }
                    };
                    let DispatchState::Signing { mut inner, .. } =
                        std::mem::replace(&mut this.state, DispatchState::Done)
                    else {
                        unreachable!("matched Signing above")
                    };
                    let dispatch_fut = Box::pin(Service::call(&mut inner, signed_req));
                    this.state = DispatchState::Dispatching { dispatch_fut };
                }
                DispatchState::Dispatching { dispatch_fut } => {
                    let out = std::task::ready!(dispatch_fut.as_mut().poll(cx)).map_err(Into::into);
                    this.state = DispatchState::Done;
                    return Poll::Ready(out);
                }
                DispatchState::Done => {
                    panic!("SignAndDispatch polled after completion")
                }
            }
        }
    }
}

/// Collects the request headers as `(&str, &str)` pairs that `aws-sigv4` can
/// consume.
///
/// # Errors
///
/// Returns [`SigV4SigningError::NonAsciiHeaderValue`] if any header value
/// contains non-ASCII bytes. The signing layer must cover every header that
/// will be sent on the wire; a header that cannot be represented as ASCII
/// cannot be included in the canonical request, so the request is rejected
/// rather than forwarded with an incomplete signature.
fn signable_headers(headers: &http::HeaderMap) -> Result<Vec<(&str, &str)>, SigV4SigningError> {
    headers
        .iter()
        .map(|(name, value)| {
            value.to_str().map(|v| (name.as_str(), v)).map_err(|_| {
                SigV4SigningError::NonAsciiHeaderValue {
                    header_name: name.to_string(),
                }
            })
        })
        .collect()
}

/// Buffered signing: drain the body, hash it, sign the canonical request,
/// and forward the same bytes to the inner service.
async fn buffered_sign<B>(
    mut parts: http::request::Parts,
    body: B,
    state: &LayerState,
    creds: AwsCredentials,
    signing_time: std::time::SystemTime,
) -> Result<Request<HttpBody>, SigV4SigningError>
where
    B: Body<Data = Bytes> + Send + Sync + 'static,
    B::Error: Into<BoxError> + Send + Sync + 'static,
{
    let body_bytes = body
        .collect()
        .await
        .map_err(|e| SigV4SigningError::BodyRead { source: e.into() })?
        .to_bytes();

    // Always set Content-Length from the drained byte count so the signed
    // value matches what is actually sent on the wire. AWS verifies
    // Content-Length against the received bytes during signature
    // verification, so a mismatch — even one set intentionally upstream —
    // would cause the request to be rejected before it reaches the service.
    parts.headers.insert(
        http::header::CONTENT_LENGTH,
        http::HeaderValue::from(body_bytes.len() as u64),
    );

    let identity = Identity::from(creds);
    let mut settings = SigningSettings::default();
    settings.payload_checksum_kind = state.payload_checksum_kind;
    let signing_params = build_v4_signing_params(
        &identity,
        &state.region,
        &state.service_name,
        signing_time,
        settings,
    )?
    .into();

    let uri = parts.uri.to_string();
    let headers = signable_headers(&parts.headers)?;

    let signable_body = if state.use_unsigned_payload {
        SignableBody::UnsignedPayload
    } else {
        SignableBody::Bytes(body_bytes.as_ref())
    };
    let signable_request = SignableRequest::new(
        parts.method.as_str(),
        uri,
        headers.into_iter(),
        signable_body,
    )
    .map_err(|source| SigV4SigningError::Signing { source })?;

    let (signing_instructions, _signature) = sigv4_sign(signable_request, &signing_params)
        .map_err(|source| SigV4SigningError::Signing { source })?
        .into_parts();

    let body: HttpBody = Full::new(body_bytes)
        .map_err(|e| -> BoxError { match e {} })
        .boxed();
    let mut signed_req = Request::from_parts(parts, body);
    signing_instructions.apply_to_request_http1x(&mut signed_req);
    Ok(signed_req)
}

/// Per-request inputs for [`chunked_sign`]. Grouped to keep the argument list
/// within the project's complexity budget.
struct ChunkedSignParams {
    body_size: u64,
    chunk_size: usize,
    creds: AwsCredentials,
    signing_time: std::time::SystemTime,
    counter_guard: AddValueGuard<u64>,
}

/// Chunked signing: sign the request with `STREAMING-AWS4-HMAC-SHA256-PAYLOAD`,
/// extract the seed signature, wrap the body in a [`ChunkedBody`] that
/// re-frames the stream into per-chunk-signed segments.
fn chunked_sign<B>(
    mut parts: http::request::Parts,
    body: B,
    state: &LayerState,
    params: ChunkedSignParams,
) -> Result<Request<HttpBody>, (SigV4SigningError, AddValueGuard<u64>)>
where
    B: Body<Data = Bytes> + Send + Sync + Unpin + 'static,
    B::Error: Into<BoxError> + Send + Sync + 'static,
{
    let ChunkedSignParams {
        body_size,
        chunk_size,
        creds,
        signing_time,
        counter_guard,
    } = params;
    // Use an immediately-invoked closure to preserve `?` while keeping
    // `guard` available to return alongside any setup error.
    let mut guard = Some(counter_guard);
    let result: Result<Request<HttpBody>, SigV4SigningError> = (|| {
        let framed_size = framed_content_length(body_size, chunk_size);

        // Headers required by the SigV4 streaming spec. Must be set before we
        // build the canonical request so they're included in SignedHeaders.
        parts.headers.insert(
            http::HeaderName::from_static("x-amz-content-sha256"),
            http::HeaderValue::from_static("STREAMING-AWS4-HMAC-SHA256-PAYLOAD"),
        );
        parts.headers.insert(
            http::header::CONTENT_ENCODING,
            http::HeaderValue::from_static("aws-chunked"),
        );
        parts.headers.insert(
            http::HeaderName::from_static("x-amz-decoded-content-length"),
            http::HeaderValue::from(body_size),
        );
        // Overwrite any caller-supplied Content-Length with the framed wire size.
        // AWS verifies Content-Length against the bytes it receives, so the signed
        // value must match what actually goes on the wire.
        parts.headers.insert(
            http::header::CONTENT_LENGTH,
            http::HeaderValue::from(framed_size),
        );

        let identity = Identity::from(creds);
        let signing_params = build_v4_signing_params(
            &identity,
            &state.region,
            &state.service_name,
            signing_time,
            SigningSettings::default(),
        )?
        .into();

        let uri = parts.uri.to_string();
        let headers = signable_headers(&parts.headers)?;

        let signable_request = SignableRequest::new(
            parts.method.as_str(),
            uri,
            headers.into_iter(),
            SignableBody::Precomputed("STREAMING-AWS4-HMAC-SHA256-PAYLOAD".to_string()),
        )
        .map_err(|source| SigV4SigningError::Signing { source })?;

        let signing_output = sigv4_sign(signable_request, &signing_params)
            .map_err(|source| SigV4SigningError::Signing { source })?;
        let seed_signature = signing_output.signature().to_string();
        let (signing_instructions, _) = signing_output.into_parts();

        let chunked_body = ChunkedBody::new(
            body,
            ChunkedBodyConfig {
                chunk_size,
                region: state.region.clone(),
                service_name: state.service_name.clone(),
                time: signing_time,
                credentials: identity,
                seed_signature,
                decoded_content_length: body_size,
                span_cx: OtelContext::current(),
                counter_guard: guard.take().unwrap(),
            },
        );
        let wrapped: HttpBody = chunked_body.boxed();

        let mut signed_req = Request::from_parts(parts, wrapped);
        signing_instructions.apply_to_request_http1x(&mut signed_req);
        Ok(signed_req)
    })();
    result.map_err(|e| (e, guard.take().unwrap()))
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::time::{Duration, SystemTime};

    use apollo_redaction::Redacted;
    use bytes::Bytes;
    use futures::stream;
    use http::{HeaderName, Method, Request, Response};
    use http_body_util::{Empty, Full, StreamBody};
    use sha2::{Digest, Sha256};
    use tower::{ServiceBuilder, ServiceExt};
    use tower_test::mock;

    use super::*;
    use crate::config::{
        BodySigning, ChunkedSigningConfig, Credentials, HardcodedCredentials, SigV4Config,
    };
    use crate::signing::SigV4SigningLayer;
    use apollo_http_client::{HttpClient, HttpClientConfig};

    type MockInner = mock::Mock<Request<HttpBody>, Response<Empty<Bytes>>>;
    type MockHandle = mock::Handle<Request<HttpBody>, Response<Empty<Bytes>>>;

    const ACCESS_KEY_ID: &str = "AKIDEXAMPLE";
    const SECRET_KEY: &str = "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY";

    fn fixed_time() -> SystemTime {
        // 2025-01-15T12:00:00Z — fixed so signatures are deterministic across runs.
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_736_942_400)
    }

    fn shared_fixed_time() -> aws_smithy_async::time::SharedTimeSource {
        aws_smithy_async::time::SharedTimeSource::new(
            crate::signing::layer::FixedTime(fixed_time()),
        )
    }

    fn hardcoded_config(service_name: &str) -> SigV4Config {
        SigV4Config {
            region: "us-east-1".into(),
            service_name: service_name.into(),
            credentials: Credentials::Hardcoded(HardcodedCredentials {
                access_key_id: ACCESS_KEY_ID.into(),
                secret_access_key: Redacted::new(SECRET_KEY.into()),
            }),
            body_signing: BodySigning::Buffered,
        }
    }

    fn test_http_client() -> HttpClient {
        HttpClient::new(&HttpClientConfig::default()).expect("build test http client")
    }

    async fn signed_layer(service_name: &str) -> SigV4SigningLayer {
        SigV4SigningLayer::with_fixed_time(
            &hardcoded_config(service_name),
            test_http_client(),
            fixed_time(),
        )
        .await
    }

    /// A signing layer with chunked signing enabled and a low threshold so the
    /// chunked path fires for modest body sizes in tests.
    async fn chunking_layer(
        service_name: &str,
        threshold: u64,
        chunk_size: u64,
    ) -> SigV4SigningLayer {
        let config = SigV4Config {
            body_signing: BodySigning::Chunked(ChunkedSigningConfig {
                threshold: crate::byte_size::ByteSize(threshold),
                chunk_size: crate::byte_size::ByteSize(chunk_size),
            }),
            ..hardcoded_config(service_name)
        };
        SigV4SigningLayer::with_fixed_time(&config, test_http_client(), fixed_time()).await
    }

    fn mock_inner() -> (MockInner, MockHandle) {
        mock::pair()
    }

    fn post_request<B>(body: B) -> Request<B> {
        Request::builder()
            .method(Method::POST)
            .uri("https://example.us-east-1.amazonaws.com/path")
            .body(body)
            .unwrap()
    }

    fn extract_header(req: &Request<HttpBody>, name: &str) -> Option<String> {
        req.headers()
            .get(HeaderName::from_bytes(name.as_bytes()).unwrap())
            .map(|v| v.to_str().unwrap().to_string())
    }

    #[tokio::test]
    async fn signed_request_attaches_authorization_and_date() {
        let layer = signed_layer("exampleservice").await;
        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let req = post_request(Full::new(Bytes::from_static(b"{\"hello\":\"world\"}")));
        let (call_result, (auth, date, token)) = tokio::join!(svc.oneshot(req), async move {
            let (signed, send) = handle.next_request().await.expect("inner service called");
            let auth =
                extract_header(&signed, "authorization").expect("authorization header present");
            let date = extract_header(&signed, "x-amz-date").expect("x-amz-date header present");
            let token = extract_header(&signed, "x-amz-security-token");
            send.send_response(Response::new(Empty::new()));
            (auth, date, token)
        });
        call_result.unwrap();
        assert!(
            auth.starts_with("AWS4-HMAC-SHA256 "),
            "unexpected authorization prefix: {auth}"
        );
        assert!(
            auth.contains(&format!(
                "Credential={ACCESS_KEY_ID}/20250115/us-east-1/exampleservice/aws4_request"
            )),
            "credential scope missing from authorization: {auth}"
        );
        assert_eq!(date, "20250115T120000Z");
        assert!(
            token.is_none(),
            "x-amz-security-token should be absent for permanent credentials"
        );
    }

    #[tokio::test]
    async fn temporary_credentials_attach_security_token() {
        use aws_credential_types::Credentials as AwsCredentials;
        use aws_credential_types::provider::SharedCredentialsProvider;

        let provider = SharedCredentialsProvider::new(AwsCredentials::new(
            ACCESS_KEY_ID,
            SECRET_KEY,
            Some("session-token-value".into()),
            None,
            "test",
        ));
        let provider =
            crate::credentials::AwsCredentialsProvider::from_shared(provider, shared_fixed_time());
        let layer = SigV4SigningLayer::from_parts(
            provider,
            "us-east-1".into(),
            "exampleservice".into(),
            shared_fixed_time(),
            None,
        );

        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let req = post_request(Full::new(Bytes::from_static(b"")));
        let (call_result, token) = tokio::join!(svc.oneshot(req), async move {
            let (signed, send) = handle.next_request().await.expect("inner service called");
            let token = extract_header(&signed, "x-amz-security-token");
            send.send_response(Response::new(Empty::new()));
            token
        });
        call_result.unwrap();
        assert_eq!(token.as_deref(), Some("session-token-value"));
    }

    #[tokio::test]
    async fn appsync_includes_x_amz_content_sha256() {
        let layer = signed_layer("appsync").await;
        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let body = Bytes::from_static(b"appsync-body");
        let req = post_request(Full::new(body.clone()));
        let (call_result, header) = tokio::join!(svc.oneshot(req), async move {
            let (signed, send) = handle.next_request().await.expect("inner service called");
            let header = extract_header(&signed, "x-amz-content-sha256")
                .expect("x-amz-content-sha256 must be present for appsync");
            send.send_response(Response::new(Empty::new()));
            header
        });
        call_result.unwrap();
        assert_eq!(header, sha256_hex(&body));
    }

    #[tokio::test]
    async fn s3_includes_x_amz_content_sha256() {
        let layer = signed_layer("s3").await;
        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let body = Bytes::from_static(b"s3-body");
        let req = post_request(Full::new(body.clone()));
        let (call_result, header) = tokio::join!(svc.oneshot(req), async move {
            let (signed, send) = handle.next_request().await.expect("inner service called");
            let header = extract_header(&signed, "x-amz-content-sha256")
                .expect("x-amz-content-sha256 must be present for s3");
            send.send_response(Response::new(Empty::new()));
            header
        });
        call_result.unwrap();
        assert_eq!(header, sha256_hex(&body));
    }

    #[tokio::test]
    async fn content_length_is_added_and_signed_when_caller_omits_it() {
        let layer = signed_layer("exampleservice").await;
        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let body = Bytes::from_static(b"hello world"); // 11 bytes
        let req = post_request(Full::new(body));
        let (call_result, (content_length, auth)) = tokio::join!(svc.oneshot(req), async move {
            let (signed, send) = handle.next_request().await.expect("inner service called");
            let content_length = extract_header(&signed, "content-length");
            let auth = extract_header(&signed, "authorization").expect("authorization present");
            send.send_response(Response::new(Empty::new()));
            (content_length, auth)
        });
        call_result.unwrap();
        assert_eq!(
            content_length.as_deref(),
            Some("11"),
            "Content-Length should be set from the buffered body size",
        );
        assert!(
            auth.contains("content-length"),
            "content-length must appear in SignedHeaders, got: {auth}"
        );
    }

    #[tokio::test]
    async fn correct_caller_content_length_is_signed() {
        // A caller-supplied Content-Length that disagrees with the actual body
        // size must be overwritten with the real byte count. AWS verifies the
        // signed Content-Length against the bytes it receives — signing the
        // wrong value would cause the request to be rejected.
        let layer = signed_layer("exampleservice").await;
        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let body = Bytes::from_static(b"hello world"); // 11 bytes, but caller says 99
        let req = Request::builder()
            .method(Method::POST)
            .uri("https://example.us-east-1.amazonaws.com/path")
            .header(http::header::CONTENT_LENGTH, "99")
            .body(Full::new(body))
            .unwrap();
        let (call_result, content_length) = tokio::join!(svc.oneshot(req), async move {
            let (signed, send) = handle.next_request().await.expect("inner service called");
            let content_length = extract_header(&signed, "content-length");
            send.send_response(Response::new(Empty::new()));
            content_length
        });
        call_result.unwrap();
        assert_eq!(
            content_length.as_deref(),
            Some("11"),
            "Content-Length must be corrected to the actual body size",
        );
    }

    #[tokio::test]
    async fn default_service_omits_x_amz_content_sha256() {
        let layer = signed_layer("exampleservice").await;
        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let req = post_request(Full::new(Bytes::from_static(b"payload")));
        let (call_result, sha256_header) = tokio::join!(svc.oneshot(req), async move {
            let (signed, send) = handle.next_request().await.expect("inner service called");
            let sha256_header = extract_header(&signed, "x-amz-content-sha256");
            send.send_response(Response::new(Empty::new()));
            sha256_header
        });
        call_result.unwrap();
        assert!(
            sha256_header.is_none(),
            "default services must not add x-amz-content-sha256",
        );
    }

    #[tokio::test]
    async fn vpc_lattice_above_threshold_stays_buffered() {
        // Bodies above `buffered_threshold` normally go chunked, but
        // `vpc-lattice-svcs` uses unsigned payload regardless of size and must
        // always take the buffered path.
        let layer = chunking_layer("vpc-lattice-svcs", 1024, 8 * 1024).await;
        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        // 4 KiB — above the 1 KiB threshold.
        let body = chunking_body(b'A', 4 * 1024);
        let req = post_request(Full::new(body));
        let (call_result, (sha256, encoding)) = tokio::join!(svc.oneshot(req), async move {
            let (signed, send) = handle.next_request().await.expect("inner service called");
            let sha256 = extract_header(&signed, "x-amz-content-sha256");
            let encoding = extract_header(&signed, "content-encoding");
            send.send_response(Response::new(Empty::new()));
            (sha256, encoding)
        });
        call_result.unwrap();

        assert!(
            sha256.is_none(),
            "vpc-lattice-svcs must not add x-amz-content-sha256 even above threshold"
        );
        assert!(
            encoding.is_none(),
            "vpc-lattice-svcs must not set Content-Encoding: aws-chunked"
        );
    }

    #[tokio::test]
    async fn vpc_lattice_treats_body_as_unsigned_payload() {
        async fn auth_for_body(body: &'static [u8]) -> String {
            let layer = signed_layer("vpc-lattice-svcs").await;
            let (inner, mut handle) = mock_inner();
            let svc = ServiceBuilder::new().layer(layer).service(inner);
            let req = post_request(Full::new(Bytes::from_static(body)));
            let (call_result, (sha256_header, auth)) = tokio::join!(svc.oneshot(req), async move {
                let (signed, send) = handle.next_request().await.expect("inner service called");
                let sha256_header = extract_header(&signed, "x-amz-content-sha256");
                let auth = extract_header(&signed, "authorization").expect("authorization present");
                send.send_response(Response::new(Empty::new()));
                (sha256_header, auth)
            });
            call_result.unwrap();
            assert!(
                sha256_header.is_none(),
                "vpc-lattice-svcs must not add x-amz-content-sha256",
            );
            auth
        }

        let auth_a = auth_for_body(b"AAAAAAA").await; // 7 bytes
        let auth_b = auth_for_body(b"ZZZZZZZ").await; // 7 bytes
        assert_eq!(
            auth_a, auth_b,
            "unsigned payload means signature must not depend on body bytes",
        );
    }

    #[tokio::test]
    async fn streaming_body_with_known_size_is_materialised_and_forwarded_unchanged() {
        let layer = signed_layer("exampleservice").await;
        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let body = SizedStreamBody::new(vec![
            Bytes::from_static(b"hello "),
            Bytes::from_static(b"world"),
        ]);
        let req = Request::builder()
            .method(Method::POST)
            .uri("https://example.us-east-1.amazonaws.com/path")
            .body(body)
            .unwrap();
        let (call_result, received) = tokio::join!(svc.oneshot(req), async move {
            let (signed, send) = handle.next_request().await.expect("inner service called");
            let received = signed.into_body().collect().await.unwrap().to_bytes();
            send.send_response(Response::new(Empty::new()));
            received
        });
        call_result.unwrap();
        assert_eq!(received.as_ref(), b"hello world");
    }

    #[tokio::test]
    async fn credential_resolution_error_propagates() {
        use aws_credential_types::provider::SharedCredentialsProvider;
        use aws_credential_types::provider::error::CredentialsError;
        use aws_credential_types::provider::future::ProvideCredentials as ProvideFuture;

        #[derive(Debug)]
        struct FailingProvider;
        impl ProvideCredentials for FailingProvider {
            fn provide_credentials<'a>(&'a self) -> ProvideFuture<'a>
            where
                Self: 'a,
            {
                ProvideFuture::new(async move { Err(CredentialsError::not_loaded("synthetic")) })
            }
        }

        let provider = crate::credentials::AwsCredentialsProvider::from_shared(
            SharedCredentialsProvider::new(FailingProvider),
            shared_fixed_time(),
        );
        let layer = SigV4SigningLayer::from_parts(
            provider,
            "us-east-1".into(),
            "exampleservice".into(),
            shared_fixed_time(),
            None,
        );

        let inner = tower::service_fn(
            async |_req: Request<HttpBody>| -> Result<Response<Empty<Bytes>>, Infallible> {
                panic!("inner service must not be called on credential error")
            },
        );
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let req: Request<Full<Bytes>> = post_request(Full::new(Bytes::from_static(b"")));
        let err = svc
            .oneshot(req)
            .await
            .expect_err("credential failure must surface");
        let sigv4_err = err
            .downcast::<SigV4SigningError>()
            .expect("error must be SigV4SigningError");
        assert!(
            matches!(*sigv4_err, SigV4SigningError::Credential { .. }),
            "expected credential error, got {sigv4_err:?}",
        );
    }

    #[tokio::test]
    async fn unknown_body_size_is_rejected_before_signing() {
        let layer = signed_layer("exampleservice").await;
        let inner = tower::service_fn(
            async |_req: Request<HttpBody>| -> Result<Response<Empty<Bytes>>, Infallible> {
                panic!("inner service must not be called for unknown-size bodies")
            },
        );
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let frames = stream::iter(vec![Ok::<_, Infallible>(http_body::Frame::data(
            Bytes::from_static(b"unknown"),
        ))]);
        let body = StreamBody::new(frames);
        let req = Request::builder()
            .method(Method::POST)
            .uri("https://example.us-east-1.amazonaws.com/path")
            .body(body)
            .unwrap();

        let err = svc
            .oneshot(req)
            .await
            .expect_err("unknown-size body must be rejected");
        let sigv4_err = err
            .downcast::<SigV4SigningError>()
            .expect("error must be SigV4SigningError");
        assert!(
            matches!(*sigv4_err, SigV4SigningError::UnknownBodySize),
            "expected unknown-size error, got {sigv4_err:?}",
        );
    }

    #[tokio::test]
    async fn invalid_request_uri_is_rejected_before_inner_service_runs() {
        let layer = signed_layer("exampleservice").await;
        let inner = tower::service_fn(
            async |_req: Request<HttpBody>| -> Result<Response<Empty<Bytes>>, Infallible> {
                panic!("inner service must not be called when the URI is invalid")
            },
        );
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let (mut parts, body) = Request::new(Full::new(Bytes::from_static(b""))).into_parts();
        parts.method = Method::POST;
        parts.uri = "/no-scheme-or-authority".parse().unwrap();
        let req: Request<Full<Bytes>> = Request::from_parts(parts, body);

        let err = svc.oneshot(req).await.expect_err("invalid URI must fail");
        let sigv4_err = err
            .downcast::<SigV4SigningError>()
            .expect("error must be SigV4SigningError");
        assert!(
            matches!(*sigv4_err, SigV4SigningError::InvalidRequestUri { .. }),
            "expected invalid URI error, got {sigv4_err:?}",
        );
    }

    #[tokio::test]
    async fn non_ascii_header_value_is_rejected() {
        let layer = signed_layer("exampleservice").await;
        let inner = tower::service_fn(
            async |_req: Request<HttpBody>| -> Result<Response<Empty<Bytes>>, Infallible> {
                panic!("inner service must not be called when a header cannot be signed")
            },
        );
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let req = Request::builder()
            .method(Method::POST)
            .uri("https://example.us-east-1.amazonaws.com/path")
            // HeaderValue::from_bytes allows arbitrary byte sequences.
            .header(
                "x-custom",
                http::HeaderValue::from_bytes(b"\xff\xfe non-ascii").unwrap(),
            )
            .body(Full::new(Bytes::from_static(b"")))
            .unwrap();

        let err = svc
            .oneshot(req)
            .await
            .expect_err("non-ASCII header value must be rejected");
        let sigv4_err = err
            .downcast::<SigV4SigningError>()
            .expect("error must be SigV4SigningError");
        assert!(
            matches!(
                *sigv4_err,
                SigV4SigningError::NonAsciiHeaderValue { ref header_name }
                    if header_name == "x-custom"
            ),
            "expected non-ASCII header error for x-custom, got {sigv4_err:?}",
        );
    }

    // ── chunked-mode tests ──────────────────────────────────────────────

    #[tokio::test]
    async fn threshold_boundary_selects_correct_mode() {
        // At exactly `buffered_threshold` the layer uses buffered signing;
        // one byte above it switches to chunked.
        const THRESHOLD: u64 = 10 * 1024;
        const CHUNK: u64 = 8 * 1024;

        async fn sha256_header_for(layer: SigV4SigningLayer, size: usize) -> Option<String> {
            let (inner, mut handle) = mock_inner();
            let svc = ServiceBuilder::new().layer(layer).service(inner);
            let body = chunking_body(b'T', size);
            let req = post_request(Full::new(body));
            let (call_result, header) = tokio::join!(svc.oneshot(req), async move {
                let (signed, send) = handle.next_request().await.expect("inner service called");
                let header = extract_header(&signed, "x-amz-content-sha256");
                send.send_response(Response::new(Empty::new()));
                header
            });
            call_result.unwrap();
            header
        }

        // At threshold: buffered — no streaming sha256 header.
        let at = sha256_header_for(
            chunking_layer("exampleservice", THRESHOLD, CHUNK).await,
            THRESHOLD as usize,
        )
        .await;
        assert!(
            at.as_deref() != Some("STREAMING-AWS4-HMAC-SHA256-PAYLOAD"),
            "body at threshold must use buffered signing"
        );

        // One byte over: chunked — streaming sha256 header present.
        let over = sha256_header_for(
            chunking_layer("exampleservice", THRESHOLD, CHUNK).await,
            THRESHOLD as usize + 1,
        )
        .await;
        assert_eq!(
            over.as_deref(),
            Some("STREAMING-AWS4-HMAC-SHA256-PAYLOAD"),
            "body one byte above threshold must use chunked signing"
        );
    }

    #[tokio::test]
    async fn chunked_mode_handles_multi_frame_input() {
        // Uses `SizedStreamBody` (multiple frames) to confirm that
        // `ChunkedBody` accumulates across natural frame boundaries correctly.
        let layer = chunking_layer("exampleservice", 10 * 1024, 8 * 1024).await;
        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        // Three 8 KiB frames → 24 KiB body delivered as separate frames.
        let frames = vec![
            chunking_body(b'A', 8 * 1024),
            chunking_body(b'B', 8 * 1024),
            chunking_body(b'C', 8 * 1024),
        ];
        let body = SizedStreamBody::new(frames);
        let req = post_request(body);
        let (call_result, (sha256, wire)) = tokio::join!(svc.oneshot(req), async move {
            let (signed, send) = handle.next_request().await.expect("inner service called");
            let sha256 = extract_header(&signed, "x-amz-content-sha256");
            let wire = signed.into_body().collect().await.unwrap().to_bytes();
            send.send_response(Response::new(Empty::new()));
            (sha256, wire)
        });
        call_result.unwrap();

        assert_eq!(
            sha256.as_deref(),
            Some("STREAMING-AWS4-HMAC-SHA256-PAYLOAD"),
            "multi-frame body above threshold must use chunked signing"
        );
        // Three data chunks plus the terminal zero-length chunk.
        let chunk_count = wire
            .windows(b"2000;chunk-signature=".len())
            .filter(|w| *w == b"2000;chunk-signature=")
            .count();
        assert_eq!(chunk_count, 3, "expected 3 framed data chunks");
        assert!(
            wire.ends_with(b"\r\n\r\n"),
            "wire must end with terminal CRLF CRLF"
        );
    }

    #[tokio::test]
    async fn chunked_mode_accumulates_across_unaligned_frames() {
        // Three 5 KiB frames with an 8 KiB chunk size: frame boundaries do not
        // align with chunk boundaries, so the accumulator must hold partial data
        // across multiple poll_frame calls before flushing a full chunk.
        //
        // 15 KiB body → one 8 KiB chunk (0x2000) + one 7 KiB chunk (0x1c00) + terminal.
        let layer = chunking_layer("exampleservice", 10 * 1024, 8 * 1024).await;
        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let frames = vec![
            chunking_body(b'A', 5 * 1024),
            chunking_body(b'B', 5 * 1024),
            chunking_body(b'C', 5 * 1024),
        ];
        let body = SizedStreamBody::new(frames);
        let req = post_request(body);
        let (call_result, wire) = tokio::join!(svc.oneshot(req), async move {
            let (signed, send) = handle.next_request().await.expect("inner service called");
            let wire = signed.into_body().collect().await.unwrap().to_bytes();
            send.send_response(Response::new(Empty::new()));
            wire
        });
        call_result.unwrap();

        let count_8k = wire
            .windows(b"2000;chunk-signature=".len())
            .filter(|w| *w == b"2000;chunk-signature=")
            .count();
        assert_eq!(count_8k, 1, "expected one full 8 KiB chunk");

        // 7 KiB remainder: 7 * 1024 = 7168 = 0x1c00.
        let count_7k = wire
            .windows(b"1c00;chunk-signature=".len())
            .filter(|w| *w == b"1c00;chunk-signature=")
            .count();
        assert_eq!(count_7k, 1, "expected one 7 KiB remainder chunk");

        assert!(
            wire.ends_with(b"\r\n\r\n"),
            "wire must end with terminal CRLF CRLF"
        );
    }

    fn chunking_body(repeat_byte: u8, total_size: usize) -> Bytes {
        Bytes::copy_from_slice(&vec![repeat_byte; total_size])
    }

    #[tokio::test]
    async fn chunked_mode_sets_streaming_payload_marker_and_headers() {
        // Threshold 10 KiB, chunk 8 KiB; body 24 KiB → three 8 KiB chunks.
        let layer = chunking_layer("exampleservice", 10 * 1024, 8 * 1024).await;
        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let body = chunking_body(b'A', 24 * 1024);
        let req = post_request(Full::new(body));
        let (call_result, (sha256, encoding, decoded_len, content_len, auth)) =
            tokio::join!(svc.oneshot(req), async move {
                let (signed, send) = handle.next_request().await.expect("inner service called");
                let sha256 = extract_header(&signed, "x-amz-content-sha256");
                let encoding = extract_header(&signed, "content-encoding");
                let decoded_len = extract_header(&signed, "x-amz-decoded-content-length");
                let content_len = extract_header(&signed, "content-length");
                let auth = extract_header(&signed, "authorization");
                send.send_response(Response::new(Empty::new()));
                (sha256, encoding, decoded_len, content_len, auth)
            });
        call_result.unwrap();

        assert_eq!(
            sha256.as_deref(),
            Some("STREAMING-AWS4-HMAC-SHA256-PAYLOAD"),
        );
        assert_eq!(encoding.as_deref(), Some("aws-chunked"));
        assert_eq!(
            decoded_len.as_deref(),
            Some((24 * 1024).to_string().as_str()),
        );
        // Content-Length is the framed size (original + per-chunk overhead + terminal chunk).
        let cl: u64 = content_len.unwrap().parse().unwrap();
        assert!(
            cl > (24 * 1024),
            "framed Content-Length {cl} must exceed the decoded length"
        );

        // The signed headers list must include the streaming-specific headers.
        let auth = auth.expect("authorization header present");
        assert!(auth.contains("content-encoding"));
        assert!(auth.contains("content-length"));
        assert!(auth.contains("x-amz-decoded-content-length"));
        assert!(auth.contains("x-amz-content-sha256"));
    }

    #[tokio::test]
    async fn chunked_mode_emits_framed_chunks_and_terminal() {
        let layer = chunking_layer("exampleservice", 10 * 1024, 8 * 1024).await;
        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        // 24 KiB body → three 8 KiB chunks + terminal.
        let body = chunking_body(b'B', 24 * 1024);
        let req = post_request(Full::new(body));
        let (call_result, wire) = tokio::join!(svc.oneshot(req), async move {
            let (signed, send) = handle.next_request().await.expect("inner service called");
            let wire = signed.into_body().collect().await.unwrap().to_bytes();
            send.send_response(Response::new(Empty::new()));
            wire
        });
        call_result.unwrap();

        // Three full data chunks (8 KiB = 0x2000 hex) each prefixed with
        // their hex size and a chunk-signature header.
        let count_2000 = wire
            .windows(b"2000;chunk-signature=".len())
            .filter(|w| *w == b"2000;chunk-signature=")
            .count();
        assert_eq!(
            count_2000,
            3,
            "expected 3 framed data chunks, wire = {} bytes",
            wire.len()
        );

        // Terminal zero-length chunk.
        let count_terminal = wire
            .windows(b"0;chunk-signature=".len())
            .filter(|w| *w == b"0;chunk-signature=")
            .count();
        assert!(
            count_terminal >= 1,
            "expected at least one terminal chunk in wire body"
        );

        // Wire body must end with the terminal CRLF CRLF.
        assert!(
            wire.ends_with(b"\r\n\r\n"),
            "wire body must end with terminal CRLF CRLF"
        );
    }

    #[tokio::test]
    async fn chunked_mode_uses_streaming_payload_in_signature() {
        // Same method/URI/headers, different bodies of the SAME size: the
        // Authorization header (seed signature) depends only on headers, so
        // both match; but the on-wire chunk signatures differ because each
        // chunk is signed over its data bytes.
        async fn run_for(body_byte: u8) -> (String, Bytes) {
            let layer = chunking_layer("exampleservice", 1024, 8 * 1024).await;
            let (inner, mut handle) = mock_inner();
            let svc = ServiceBuilder::new().layer(layer).service(inner);
            let req = post_request(Full::new(chunking_body(body_byte, 16 * 1024)));
            let (call_result, (auth, wire)) = tokio::join!(svc.oneshot(req), async move {
                let (signed, send) = handle.next_request().await.expect("inner service called");
                let auth = extract_header(&signed, "authorization").unwrap();
                let wire = signed.into_body().collect().await.unwrap().to_bytes();
                send.send_response(Response::new(Empty::new()));
                (auth, wire)
            });
            call_result.unwrap();
            (auth, wire)
        }

        let (auth_a, wire_a) = run_for(b'A').await;
        let (auth_b, wire_b) = run_for(b'B').await;
        assert_eq!(
            auth_a, auth_b,
            "seed signature depends on headers only — should match for same-sized bodies"
        );
        assert_ne!(
            wire_a, wire_b,
            "per-chunk signatures sign the data — wires must differ for different bodies"
        );
    }

    #[tokio::test]
    async fn chunked_body_read_error_surfaces_as_sigv4_error() {
        // Body that succeeds on the first frame and fails on the second, while
        // reporting a fixed total size so chunked mode fires. Exercises the
        // error-propagation path in ChunkedBody::poll_frame.
        struct FailingBody {
            frame_count: u32,
        }

        impl http_body::Body for FailingBody {
            type Data = Bytes;
            type Error = BoxError;

            fn poll_frame(
                mut self: std::pin::Pin<&mut Self>,
                _cx: &mut std::task::Context<'_>,
            ) -> std::task::Poll<Option<Result<http_body::Frame<Bytes>, BoxError>>> {
                self.frame_count += 1;
                if self.frame_count == 1 {
                    std::task::Poll::Ready(Some(Ok(http_body::Frame::data(chunking_body(
                        b'X',
                        8 * 1024,
                    )))))
                } else {
                    std::task::Poll::Ready(Some(Err("synthetic read error".into())))
                }
            }

            fn size_hint(&self) -> http_body::SizeHint {
                // 24 KiB — above the 10 KiB threshold, so chunked mode fires.
                http_body::SizeHint::with_exact(24 * 1024)
            }
        }

        let layer = chunking_layer("exampleservice", 10 * 1024, 8 * 1024).await;
        let inner = tower::service_fn(async |req: Request<HttpBody>| {
            req.into_body()
                .collect()
                .await
                .map(|_| Response::new(Empty::<Bytes>::new()))
        });
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let req = post_request(FailingBody { frame_count: 0 });
        let err = svc
            .oneshot(req)
            .await
            .expect_err("body read error must surface to the caller");

        assert!(
            err.downcast_ref::<SigV4SigningError>()
                .map(|e| matches!(e, SigV4SigningError::BodyRead { .. }))
                .unwrap_or(false),
            "expected SigV4SigningError::BodyRead, got {err:?}",
        );
    }

    // ── observability tests ─────────────────────────────────────────────

    #[tokio::test]
    async fn signing_records_span_and_metric_on_success() {
        use apollo_opentelemetry_test::{TelemetryContext, assert_metric, assert_span};

        let ctx = TelemetryContext::new();

        let layer = signed_layer("appsync").await;
        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let req = post_request(Full::new(Bytes::from_static(b"body")));
        let (call_result, _) = tokio::join!(svc.oneshot(req), async move {
            let (_, send) = handle.next_request().await.expect("inner service called");
            send.send_response(Response::new(Empty::new()));
        });
        call_result.unwrap();

        assert_span!(
            ctx,
            "apollo.sigv4.signing",
            "apollo.sigv4.signing.service" = "appsync",
            "cloud.region" = "us-east-1",
            !"error.type",
        );
        assert_metric!(
            ctx,
            "apollo.sigv4.signing.requests",
            "apollo.sigv4.signing.service" = "appsync",
            !"error.type",
        );
    }

    #[tokio::test]
    async fn signing_records_credential_error_type() {
        use apollo_opentelemetry_test::{TelemetryContext, assert_metric, assert_span};
        use aws_credential_types::provider::SharedCredentialsProvider;
        use aws_credential_types::provider::error::CredentialsError;
        use aws_credential_types::provider::future::ProvideCredentials as ProvideFuture;

        let ctx = TelemetryContext::new();

        #[derive(Debug)]
        struct FailingProvider;
        impl ProvideCredentials for FailingProvider {
            fn provide_credentials<'a>(&'a self) -> ProvideFuture<'a>
            where
                Self: 'a,
            {
                ProvideFuture::new(async move { Err(CredentialsError::not_loaded("synthetic")) })
            }
        }

        let provider = crate::credentials::AwsCredentialsProvider::from_shared(
            SharedCredentialsProvider::new(FailingProvider),
            shared_fixed_time(),
        );
        let layer = SigV4SigningLayer::from_parts(
            provider,
            "us-east-1".into(),
            "appsync".into(),
            shared_fixed_time(),
            None,
        );
        let inner = tower::service_fn(
            async |_req: Request<HttpBody>| -> Result<Response<Empty<Bytes>>, Infallible> {
                panic!("inner service must not be called on credential error")
            },
        );
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let req = post_request(Full::new(Bytes::from_static(b"")));
        let _ = svc.oneshot(req).await;

        assert_span!(
            ctx,
            "apollo.sigv4.signing",
            "error.type" = "credential_error"
        );
        assert_metric!(
            ctx,
            "apollo.sigv4.signing.requests",
            "error.type" = "credential_error",
        );
    }

    #[tokio::test]
    async fn signing_records_signing_error_type() {
        use apollo_opentelemetry_test::{TelemetryContext, assert_metric, assert_span};

        let ctx = TelemetryContext::new();

        let layer = signed_layer("appsync").await;
        let inner = tower::service_fn(
            async |_req: Request<HttpBody>| -> Result<Response<Empty<Bytes>>, Infallible> {
                panic!("inner service must not be called when URI is invalid")
            },
        );
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let (mut parts, body) = Request::new(Full::new(Bytes::from_static(b""))).into_parts();
        parts.method = Method::POST;
        parts.uri = "/no-scheme-or-authority".parse().unwrap();
        let req = Request::from_parts(parts, body);
        let _ = svc.oneshot(req).await;

        assert_span!(ctx, "apollo.sigv4.signing", "error.type" = "signing_error");
        assert_metric!(
            ctx,
            "apollo.sigv4.signing.requests",
            "error.type" = "signing_error",
        );
    }

    #[tokio::test]
    async fn chunked_signing_records_span_and_metric_on_success() {
        use apollo_opentelemetry_test::{TelemetryContext, assert_metric, assert_span};

        let ctx = TelemetryContext::new();

        // Threshold 10 KiB, body 24 KiB — forces chunked path.
        let layer = chunking_layer("s3", 10 * 1024, 8 * 1024).await;
        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let body = chunking_body(b'A', 24 * 1024);
        let req = post_request(Full::new(body));
        let (call_result, _) = tokio::join!(svc.oneshot(req), async move {
            let (signed, send) = handle.next_request().await.expect("inner service called");
            // Consume the full chunked body before sending the response so the
            // span — which is held open by ChunkedBody — closes here.
            let _ = signed.into_body().collect().await.unwrap();
            send.send_response(Response::new(Empty::new()));
        });
        call_result.unwrap();

        assert_span!(
            ctx,
            "apollo.sigv4.signing",
            "apollo.sigv4.signing.service" = "s3",
            "cloud.region" = "us-east-1",
            !"error.type",
        );
        assert_metric!(
            ctx,
            "apollo.sigv4.signing.requests",
            "apollo.sigv4.signing.service" = "s3",
            !"error.type",
        );
    }

    #[tokio::test]
    async fn chunked_signing_records_error_type_on_streaming_body_error() {
        // Verifies that a body-read failure during chunked streaming sets
        // error.type on the span. Because the span stays open until ChunkedBody
        // is dropped, the attribute must be set even though signing setup itself
        // succeeded.
        use apollo_opentelemetry_test::{TelemetryContext, assert_metric, assert_span};

        let ctx = TelemetryContext::new();

        struct FailingBody {
            frame_count: u32,
        }

        impl http_body::Body for FailingBody {
            type Data = Bytes;
            type Error = BoxError;

            fn poll_frame(
                mut self: std::pin::Pin<&mut Self>,
                _cx: &mut std::task::Context<'_>,
            ) -> std::task::Poll<Option<Result<http_body::Frame<Bytes>, BoxError>>> {
                self.frame_count += 1;
                if self.frame_count == 1 {
                    std::task::Poll::Ready(Some(Ok(http_body::Frame::data(chunking_body(
                        b'X',
                        8 * 1024,
                    )))))
                } else {
                    std::task::Poll::Ready(Some(Err("synthetic read error".into())))
                }
            }

            fn size_hint(&self) -> http_body::SizeHint {
                http_body::SizeHint::with_exact(24 * 1024)
            }
        }

        let layer = chunking_layer("s3", 10 * 1024, 8 * 1024).await;
        let inner = tower::service_fn(async |req: Request<HttpBody>| {
            req.into_body()
                .collect()
                .await
                .map(|_| Response::new(Empty::<Bytes>::new()))
        });
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let req = post_request(FailingBody { frame_count: 0 });
        let _ = svc.oneshot(req).await;

        assert_span!(ctx, "apollo.sigv4.signing", "error.type" = "signing_error");
        assert_metric!(
            ctx,
            "apollo.sigv4.signing.requests",
            "apollo.sigv4.signing.service" = "s3",
            "error.type" = "signing_error",
        );
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        hex::encode(hasher.finalize())
    }

    /// A multi-frame [`Body`] whose total size is known up front — the layer
    /// is allowed to consume the frames lazily but can still set
    /// `x-amz-decoded-content-length` from `size_hint().exact()`.
    struct SizedStreamBody {
        frames: std::collections::VecDeque<Bytes>,
        remaining: u64,
    }

    impl SizedStreamBody {
        fn new(frames: Vec<Bytes>) -> Self {
            let remaining = frames.iter().map(|b| b.len() as u64).sum();
            Self {
                frames: frames.into(),
                remaining,
            }
        }
    }

    impl http_body::Body for SizedStreamBody {
        type Data = Bytes;
        type Error = Infallible;

        fn poll_frame(
            mut self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<Result<http_body::Frame<Bytes>, Infallible>>> {
            match self.frames.pop_front() {
                Some(bytes) => {
                    self.remaining -= bytes.len() as u64;
                    std::task::Poll::Ready(Some(Ok(http_body::Frame::data(bytes))))
                }
                None => std::task::Poll::Ready(None),
            }
        }

        fn size_hint(&self) -> http_body::SizeHint {
            http_body::SizeHint::with_exact(self.remaining)
        }
    }
}
