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

use super::build_v4_signing_params;
use super::error::SigV4SigningError;
use super::layer::LayerState;

/// Body type the layer forwards to its inner service. Matches
/// [`apollo_http_client::HttpBody`] so the signing layer composes directly
/// with `apollo_http_client::HttpClient` and any other `Service<Request<BoxBody<Bytes, BoxError>>>`.
pub(super) type HttpBody = BoxBody<Bytes, BoxError>;

/// Tower [`Service`] that signs requests with AWS SigV4 and forwards the
/// signed request to the inner service. See [`SigV4SigningLayer`](super::SigV4SigningLayer)
/// for layer-ordering constraints.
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
        let not_ready_replica = self.inner.clone();
        let inner = std::mem::replace(&mut self.inner, not_ready_replica);
        let state = self.state.clone();
        let (parts, body) = req.into_parts();

        let sign_fut: SignFuture = Box::pin(async move {
            // SigV4 needs an absolute URI: the scheme and authority feed into
            // the canonical `host` covered by the signature. Reject early —
            // aws-sigv4 panics on a missing authority rather than returning
            // an error.
            if parts.uri.scheme().is_none() {
                return Err(SigV4SigningError::InvalidRequestUri {
                    component: "scheme",
                }
                .into());
            }
            if parts.uri.authority().is_none() {
                return Err(SigV4SigningError::InvalidRequestUri {
                    component: "authority",
                }
                .into());
            }

            // SigV4 requires a knowable body size to hash upfront. Bodies that
            // can't self-report a size aren't signable in a single request, so
            // reject before draining.
            body.size_hint()
                .exact()
                .ok_or(SigV4SigningError::UnknownBodySize)?;

            let creds = state
                .provider
                .provide_credentials()
                .await
                .map_err(|source| SigV4SigningError::Credential { source })?;
            let signing_time = state.time_source.now();

            buffered_sign(parts, body, &state, creds, signing_time).await
        });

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
// Implementation note: this is a concrete state-machine struct rather than a
// `Pin<Box<dyn Future>>` so the inner service's future is held by value. The
// `Box::pin(async move { ... inner.call(req).await })` shape would trigger a
// higher-ranked `Send` inference failure when `S: Service<Request<T>>` is
// generic and `T` contains a trait-object lifetime (the `Box<dyn Error + Send
// + Sync>` inside `BoxError`).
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
                    // Take owned access to the variant so `inner` moves out.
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
fn signable_headers(
    headers: &http::HeaderMap,
) -> Result<Vec<(&str, &str)>, SigV4SigningError> {
    headers
        .iter()
        .map(|(name, value)| {
            value
                .to_str()
                .map(|v| (name.as_str(), v))
                .map_err(|_| SigV4SigningError::NonAsciiHeaderValue {
                    header_name: name.to_string(),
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
) -> Result<Request<HttpBody>, BoxError>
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
    parts
        .headers
        .insert(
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

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::time::{Duration, SystemTime};

    use apollo_redaction::Redacted;
    use bytes::Bytes;
    use futures::stream;
    use http::{HeaderName, Method, Request, Response};
    use http_body_util::{BodyExt as _, Empty, Full, StreamBody};
    use sha2::{Digest, Sha256};
    use tower::{ServiceBuilder, ServiceExt};
    use tower_test::mock;

    use super::*;
    use crate::config::{Credentials, HardcodedCredentials, SigV4Config};
    use crate::signing::SigV4SigningLayer;
    use apollo_http_client::{HttpClient, HttpClientConfig};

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

    /// Creates a mock inner service paired with a handle for inspecting the
    /// signed request the layer forwards downstream.
    fn mock_inner() -> (
        mock::Mock<Request<HttpBody>, Response<Empty<Bytes>>>,
        mock::Handle<Request<HttpBody>, Response<Empty<Bytes>>>,
    ) {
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
        let (call_result, (auth, date, token)) = tokio::join!(
            svc.oneshot(req),
            async move {
                let (signed, send) = handle.next_request().await.expect("inner service called");
                let auth = extract_header(&signed, "authorization")
                    .expect("authorization header present");
                let date =
                    extract_header(&signed, "x-amz-date").expect("x-amz-date header present");
                let token = extract_header(&signed, "x-amz-security-token");
                send.send_response(Response::new(Empty::new()));
                (auth, date, token)
            }
        );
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
        );

        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let req = post_request(Full::new(Bytes::from_static(b"")));
        let (call_result, token) = tokio::join!(
            svc.oneshot(req),
            async move {
                let (signed, send) = handle.next_request().await.expect("inner service called");
                let token = extract_header(&signed, "x-amz-security-token");
                send.send_response(Response::new(Empty::new()));
                token
            }
        );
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
        let (call_result, header) = tokio::join!(
            svc.oneshot(req),
            async move {
                let (signed, send) = handle.next_request().await.expect("inner service called");
                let header = extract_header(&signed, "x-amz-content-sha256")
                    .expect("x-amz-content-sha256 must be present for appsync");
                send.send_response(Response::new(Empty::new()));
                header
            }
        );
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
        let (call_result, header) = tokio::join!(
            svc.oneshot(req),
            async move {
                let (signed, send) = handle.next_request().await.expect("inner service called");
                let header = extract_header(&signed, "x-amz-content-sha256")
                    .expect("x-amz-content-sha256 must be present for s3");
                send.send_response(Response::new(Empty::new()));
                header
            }
        );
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
        let (call_result, (content_length, auth)) = tokio::join!(
            svc.oneshot(req),
            async move {
                let (signed, send) = handle.next_request().await.expect("inner service called");
                let content_length = extract_header(&signed, "content-length");
                let auth = extract_header(&signed, "authorization").expect("authorization present");
                send.send_response(Response::new(Empty::new()));
                (content_length, auth)
            }
        );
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
    async fn caller_supplied_content_length_is_preserved_and_signed() {
        let layer = signed_layer("exampleservice").await;
        let (inner, mut handle) = mock_inner();
        let svc = ServiceBuilder::new().layer(layer).service(inner);

        let body = Bytes::from_static(b"hello world"); // 11 bytes
        let req = Request::builder()
            .method(Method::POST)
            .uri("https://example.us-east-1.amazonaws.com/path")
            .header(http::header::CONTENT_LENGTH, "11")
            .body(Full::new(body))
            .unwrap();
        let (call_result, (content_length, auth)) = tokio::join!(
            svc.oneshot(req),
            async move {
                let (signed, send) = handle.next_request().await.expect("inner service called");
                let content_length = extract_header(&signed, "content-length");
                let auth = extract_header(&signed, "authorization").expect("authorization present");
                send.send_response(Response::new(Empty::new()));
                (content_length, auth)
            }
        );
        call_result.unwrap();
        assert_eq!(
            content_length.as_deref(),
            Some("11"),
            "caller-supplied Content-Length must be preserved",
        );
        assert!(
            auth.contains("content-length"),
            "content-length must appear in SignedHeaders, got: {auth}"
        );
    }

    #[tokio::test]
    async fn wrong_caller_supplied_content_length_is_corrected() {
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
        let (call_result, content_length) = tokio::join!(
            svc.oneshot(req),
            async move {
                let (signed, send) = handle.next_request().await.expect("inner service called");
                let content_length = extract_header(&signed, "content-length");
                send.send_response(Response::new(Empty::new()));
                content_length
            }
        );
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
        let (call_result, sha256_header) = tokio::join!(
            svc.oneshot(req),
            async move {
                let (signed, send) = handle.next_request().await.expect("inner service called");
                let sha256_header = extract_header(&signed, "x-amz-content-sha256");
                send.send_response(Response::new(Empty::new()));
                sha256_header
            }
        );
        call_result.unwrap();
        assert!(
            sha256_header.is_none(),
            "default services must not add x-amz-content-sha256",
        );
    }

    #[tokio::test]
    async fn vpc_lattice_treats_body_as_unsigned_payload() {
        async fn auth_for_body(body: &'static [u8]) -> String {
            let layer = signed_layer("vpc-lattice-svcs").await;
            let (inner, mut handle) = mock_inner();
            let svc = ServiceBuilder::new().layer(layer).service(inner);
            let req = post_request(Full::new(Bytes::from_static(body)));
            let (call_result, (sha256_header, auth)) = tokio::join!(
                svc.oneshot(req),
                async move {
                    let (signed, send) =
                        handle.next_request().await.expect("inner service called");
                    let sha256_header = extract_header(&signed, "x-amz-content-sha256");
                    let auth =
                        extract_header(&signed, "authorization").expect("authorization present");
                    send.send_response(Response::new(Empty::new()));
                    (sha256_header, auth)
                }
            );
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
        let (call_result, received) = tokio::join!(
            svc.oneshot(req),
            async move {
                let (signed, send) = handle.next_request().await.expect("inner service called");
                let received = signed.into_body().collect().await.unwrap().to_bytes();
                send.send_response(Response::new(Empty::new()));
                received
            }
        );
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
