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
use super::chunked::{ChunkedBody, ChunkedBodyConfig, framed_content_length};
use super::error::SigV4SigningError;
use super::layer::LayerState;

/// Body type the layer forwards to its inner service. Matches
/// [`apollo_http_client::HttpBody`] so the signing layer composes directly
/// with `apollo_http_client::HttpClient` and any other `Service<Request<BoxBody<Bytes, BoxError>>>`.
pub(super) type HttpBody = BoxBody<Bytes, BoxError>;

/// Tower [`Service`] that signs requests with AWS SigV4 and forwards the
/// signed request to the inner service. See
/// [`SigV4SigningLayer`](super::SigV4SigningLayer) for the auto-selected
/// buffered vs chunked behaviour and layer-ordering constraints.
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

            // SigV4 requires a knowable body size — either to hash the body
            // upfront (buffered mode) or to declare `x-amz-decoded-content-length`
            // (chunked mode). Bodies that can't self-report a size aren't
            // signable in a single request, so reject before draining.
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

            // Mode selection. Unsigned-payload services (e.g. vpc-lattice-svcs)
            // always go through the buffered path since chunked signing doesn't
            // apply when the body isn't part of the signature.
            let use_chunked = !state.use_unsigned_payload && body_size > state.buffered_threshold;

            if use_chunked {
                chunked_sign(parts, body, body_size, &state, creds, signing_time).await
            } else {
                buffered_sign(parts, body, &state, creds, signing_time).await
            }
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
        // `Self` is `Unpin`: all fields are themselves `Unpin` (`Pin<Box<…>>`
        // is always `Unpin`; `S: Unpin` is required by the bound).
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

/// Collect the request's headers into an `&str`-pair vector that
/// `aws-sigv4` can consume. Non-ASCII header values are silently dropped —
/// they can't appear in a SigV4 canonical request.
fn signable_header_vec(headers: &http::HeaderMap) -> Vec<(&str, &str)> {
    headers
        .iter()
        .filter_map(|(name, value)| value.to_str().ok().map(|v| (name.as_str(), v)))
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

    // Set Content-Length from the drained body so it's included in the
    // canonical request and signed (matches the official AWS SDKs). A
    // caller-supplied value is preserved — if it's wrong, hyper or the
    // server will surface the mismatch.
    parts
        .headers
        .entry(http::header::CONTENT_LENGTH)
        .or_insert_with(|| http::HeaderValue::from(body_bytes.len() as u64));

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
    let header_vec = signable_header_vec(&parts.headers);

    let signable_body = if state.use_unsigned_payload {
        SignableBody::UnsignedPayload
    } else {
        SignableBody::Bytes(body_bytes.as_ref())
    };
    let signable_request = SignableRequest::new(
        parts.method.as_str(),
        uri,
        header_vec.iter().copied(),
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

/// Chunked signing: sign the request with `STREAMING-AWS4-HMAC-SHA256-PAYLOAD`,
/// extract the seed signature, wrap the body in a [`ChunkedBody`] that
/// re-frames the stream into per-chunk-signed segments.
async fn chunked_sign<B>(
    mut parts: http::request::Parts,
    body: B,
    body_size: u64,
    state: &LayerState,
    creds: AwsCredentials,
    signing_time: std::time::SystemTime,
) -> Result<Request<HttpBody>, BoxError>
where
    B: Body<Data = Bytes> + Send + Sync + Unpin + 'static,
    B::Error: Into<BoxError> + Send + Sync + 'static,
{
    let framed_size = framed_content_length(body_size, state.chunk_size);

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
    parts.headers.insert(
        http::header::CONTENT_LENGTH,
        http::HeaderValue::from(framed_size),
    );

    let identity = Identity::from(creds.clone());
    let signing_params = build_v4_signing_params(
        &identity,
        &state.region,
        &state.service_name,
        signing_time,
        SigningSettings::default(),
    )?
    .into();

    let uri = parts.uri.to_string();
    let header_vec = signable_header_vec(&parts.headers);

    let signable_request = SignableRequest::new(
        parts.method.as_str(),
        uri,
        header_vec.iter().copied(),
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
            chunk_size: state.chunk_size as usize,
            region: state.region.clone(),
            service_name: state.service_name.clone(),
            time: signing_time,
            credentials: creds,
            seed_signature,
            decoded_content_length: body_size,
        },
    );
    let wrapped: HttpBody = chunked_body.boxed();

    let mut signed_req = Request::from_parts(parts, wrapped);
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
    use http::{HeaderName, Method, Request, Response, StatusCode};
    use http_body_util::{BodyExt as _, Empty, Full, StreamBody};
    use sha2::{Digest, Sha256};
    use tower::{Service, ServiceBuilder, ServiceExt};

    use super::*;
    use crate::config::{Credentials, HardcodedCredentials, SigV4Config};
    use crate::signing::SigV4SigningLayer;
    use apollo_http_client::HttpClientConfig;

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

    async fn signed_layer(service_name: &str) -> SigV4SigningLayer {
        SigV4SigningLayer::with_fixed_time(
            &hardcoded_config(service_name),
            &HttpClientConfig::default(),
            fixed_time(),
        )
        .await
        .expect("layer builds")
    }

    /// A signing layer with a low `buffered_threshold` so the chunked path
    /// fires for modest body sizes in tests.
    async fn chunking_layer(
        service_name: &str,
        threshold: u64,
        chunk_size: u64,
    ) -> SigV4SigningLayer {
        SigV4SigningLayer::with_fixed_time_and_thresholds(
            &hardcoded_config(service_name),
            &HttpClientConfig::default(),
            fixed_time(),
            threshold,
            chunk_size,
        )
        .await
        .expect("layer builds")
    }

    type CapturedRequest = std::sync::Arc<std::sync::Mutex<Option<Request<HttpBody>>>>;

    fn capture_service() -> (
        impl Service<
            Request<HttpBody>,
            Response = Response<Empty<Bytes>>,
            Error = Infallible,
            Future = impl Send,
        > + Clone,
        CapturedRequest,
    ) {
        let slot: CapturedRequest = std::sync::Arc::new(std::sync::Mutex::new(None));
        let slot_clone = slot.clone();
        let svc = tower::service_fn(move |req: Request<HttpBody>| {
            let slot = slot_clone.clone();
            async move {
                *slot.lock().unwrap() = Some(req);
                Ok::<_, Infallible>(
                    Response::builder()
                        .status(StatusCode::OK)
                        .body(Empty::new())
                        .unwrap(),
                )
            }
        });
        (svc, slot)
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
        let (capture, slot) = capture_service();
        let svc = ServiceBuilder::new().layer(layer).service(capture);

        let req = post_request(Full::new(Bytes::from_static(b"{\"hello\":\"world\"}")));
        let _ = svc.oneshot(req).await.unwrap();

        let signed = slot.lock().unwrap().take().expect("captured");
        let auth = extract_header(&signed, "authorization").expect("authorization header present");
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
        assert_eq!(
            extract_header(&signed, "x-amz-date").as_deref(),
            Some("20250115T120000Z"),
        );
        assert!(
            extract_header(&signed, "x-amz-security-token").is_none(),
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
            crate::signing::layer::DEFAULT_BUFFERED_THRESHOLD,
            crate::signing::layer::DEFAULT_CHUNK_SIZE,
        );

        let (capture, slot) = capture_service();
        let svc = ServiceBuilder::new().layer(layer).service(capture);

        let req = post_request(Full::new(Bytes::from_static(b"")));
        let _ = svc.oneshot(req).await.unwrap();
        let signed = slot.lock().unwrap().take().expect("captured");

        assert_eq!(
            extract_header(&signed, "x-amz-security-token").as_deref(),
            Some("session-token-value"),
        );
    }

    #[tokio::test]
    async fn appsync_includes_x_amz_content_sha256() {
        let layer = signed_layer("appsync").await;
        let (capture, slot) = capture_service();
        let svc = ServiceBuilder::new().layer(layer).service(capture);

        let body = Bytes::from_static(b"appsync-body");
        let req = post_request(Full::new(body.clone()));
        let _ = svc.oneshot(req).await.unwrap();

        let signed = slot.lock().unwrap().take().expect("captured");
        let header = extract_header(&signed, "x-amz-content-sha256")
            .expect("x-amz-content-sha256 must be present for appsync");
        assert_eq!(header, sha256_hex(&body));
    }

    #[tokio::test]
    async fn s3_includes_x_amz_content_sha256() {
        let layer = signed_layer("s3").await;
        let (capture, slot) = capture_service();
        let svc = ServiceBuilder::new().layer(layer).service(capture);

        let body = Bytes::from_static(b"s3-body");
        let req = post_request(Full::new(body.clone()));
        let _ = svc.oneshot(req).await.unwrap();

        let signed = slot.lock().unwrap().take().expect("captured");
        let header = extract_header(&signed, "x-amz-content-sha256")
            .expect("x-amz-content-sha256 must be present for s3");
        assert_eq!(header, sha256_hex(&body));
    }

    #[tokio::test]
    async fn content_length_is_added_and_signed_when_caller_omits_it() {
        let layer = signed_layer("exampleservice").await;
        let (capture, slot) = capture_service();
        let svc = ServiceBuilder::new().layer(layer).service(capture);

        let body = Bytes::from_static(b"hello world"); // 11 bytes
        let req = post_request(Full::new(body));
        let _ = svc.oneshot(req).await.unwrap();

        let signed = slot.lock().unwrap().take().expect("captured");
        assert_eq!(
            extract_header(&signed, "content-length").as_deref(),
            Some("11"),
            "Content-Length should be set from the buffered body size",
        );
        let auth = extract_header(&signed, "authorization").expect("authorization present");
        assert!(
            auth.contains("content-length"),
            "content-length must appear in SignedHeaders, got: {auth}"
        );
    }

    #[tokio::test]
    async fn caller_supplied_content_length_is_preserved_and_signed() {
        let layer = signed_layer("exampleservice").await;
        let (capture, slot) = capture_service();
        let svc = ServiceBuilder::new().layer(layer).service(capture);

        let body = Bytes::from_static(b"hello world"); // 11 bytes
        let req = Request::builder()
            .method(Method::POST)
            .uri("https://example.us-east-1.amazonaws.com/path")
            .header(http::header::CONTENT_LENGTH, "11")
            .body(Full::new(body))
            .unwrap();
        let _ = svc.oneshot(req).await.unwrap();

        let signed = slot.lock().unwrap().take().expect("captured");
        assert_eq!(
            extract_header(&signed, "content-length").as_deref(),
            Some("11"),
            "caller-supplied Content-Length must be preserved",
        );
        let auth = extract_header(&signed, "authorization").expect("authorization present");
        assert!(
            auth.contains("content-length"),
            "content-length must appear in SignedHeaders, got: {auth}"
        );
    }

    #[tokio::test]
    async fn default_service_omits_x_amz_content_sha256() {
        let layer = signed_layer("exampleservice").await;
        let (capture, slot) = capture_service();
        let svc = ServiceBuilder::new().layer(layer).service(capture);

        let req = post_request(Full::new(Bytes::from_static(b"payload")));
        let _ = svc.oneshot(req).await.unwrap();

        let signed = slot.lock().unwrap().take().expect("captured");
        assert!(
            extract_header(&signed, "x-amz-content-sha256").is_none(),
            "default services must not add x-amz-content-sha256",
        );
    }

    #[tokio::test]
    async fn vpc_lattice_treats_body_as_unsigned_payload() {
        async fn auth_for_body(body: &'static [u8]) -> String {
            let layer = signed_layer("vpc-lattice-svcs").await;
            let (capture, slot) = capture_service();
            let svc = ServiceBuilder::new().layer(layer).service(capture);
            let req = post_request(Full::new(Bytes::from_static(body)));
            let _ = svc.oneshot(req).await.unwrap();
            let signed = slot.lock().unwrap().take().expect("captured");
            assert!(
                extract_header(&signed, "x-amz-content-sha256").is_none(),
                "vpc-lattice-svcs must not add x-amz-content-sha256",
            );
            extract_header(&signed, "authorization").expect("authorization present")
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
        let (capture, slot) = capture_service();
        let svc = ServiceBuilder::new().layer(layer).service(capture);

        let body = SizedStreamBody::new(vec![
            Bytes::from_static(b"hello "),
            Bytes::from_static(b"world"),
        ]);
        let req = Request::builder()
            .method(Method::POST)
            .uri("https://example.us-east-1.amazonaws.com/path")
            .body(body)
            .unwrap();
        let _ = svc.oneshot(req).await.unwrap();

        let signed = slot.lock().unwrap().take().expect("captured");
        let received = signed.into_body().collect().await.unwrap().to_bytes();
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
            crate::signing::layer::DEFAULT_BUFFERED_THRESHOLD,
            crate::signing::layer::DEFAULT_CHUNK_SIZE,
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
    async fn layer_and_service_are_clone_and_debug() {
        let layer = signed_layer("exampleservice").await;
        let _layer_clone = layer.clone();
        let _layer_debug = format!("{layer:?}");

        #[derive(Clone, Debug)]
        struct NoopInner;
        impl tower::Service<Request<HttpBody>> for NoopInner {
            type Response = Response<Empty<Bytes>>;
            type Error = Infallible;
            type Future = std::pin::Pin<
                Box<dyn std::future::Future<Output = Result<Self::Response, Infallible>> + Send>,
            >;
            fn poll_ready(
                &mut self,
                _cx: &mut std::task::Context<'_>,
            ) -> std::task::Poll<Result<(), Infallible>> {
                std::task::Poll::Ready(Ok(()))
            }
            fn call(&mut self, _req: Request<HttpBody>) -> Self::Future {
                Box::pin(async {
                    Ok(Response::builder()
                        .status(StatusCode::OK)
                        .body(Empty::new())
                        .unwrap())
                })
            }
        }
        let svc = ServiceBuilder::new().layer(layer).service(NoopInner);
        let _svc_clone = svc.clone();
        let _svc_debug = format!("{svc:?}");
    }

    // ── chunked-mode tests ──────────────────────────────────────────────

    /// Large enough to exceed the test threshold so the chunked branch is
    /// exercised. Returns body bytes + the per-chunk size used.
    fn chunking_body(repeat_byte: u8, total_size: usize) -> Bytes {
        Bytes::copy_from_slice(&vec![repeat_byte; total_size])
    }

    #[tokio::test]
    async fn chunked_mode_sets_streaming_payload_marker_and_headers() {
        // Threshold 10 KiB, chunk 8 KiB; body 24 KiB → three 8 KiB chunks.
        let layer = chunking_layer("exampleservice", 10 * 1024, 8 * 1024).await;
        let (capture, slot) = capture_service();
        let svc = ServiceBuilder::new().layer(layer).service(capture);

        let body = chunking_body(b'A', 24 * 1024);
        let req = post_request(Full::new(body));
        let _ = svc.oneshot(req).await.unwrap();

        let signed = slot.lock().unwrap().take().expect("captured");
        assert_eq!(
            extract_header(&signed, "x-amz-content-sha256").as_deref(),
            Some("STREAMING-AWS4-HMAC-SHA256-PAYLOAD"),
        );
        assert_eq!(
            extract_header(&signed, "content-encoding").as_deref(),
            Some("aws-chunked"),
        );
        assert_eq!(
            extract_header(&signed, "x-amz-decoded-content-length").as_deref(),
            Some((24 * 1024).to_string().as_str()),
        );
        // Content-Length is the framed size (original + per-chunk overhead +
        // terminal chunk).
        let cl: u64 = extract_header(&signed, "content-length")
            .unwrap()
            .parse()
            .unwrap();
        assert!(
            cl > (24 * 1024),
            "framed Content-Length {cl} must exceed the decoded length"
        );

        // The signed headers list must include the streaming-specific headers.
        let auth = extract_header(&signed, "authorization").expect("authorization");
        assert!(auth.contains("content-encoding"));
        assert!(auth.contains("content-length"));
        assert!(auth.contains("x-amz-decoded-content-length"));
        assert!(auth.contains("x-amz-content-sha256"));
    }

    #[tokio::test]
    async fn chunked_mode_emits_framed_chunks_and_terminal() {
        let layer = chunking_layer("exampleservice", 10 * 1024, 8 * 1024).await;
        let (capture, slot) = capture_service();
        let svc = ServiceBuilder::new().layer(layer).service(capture);

        // 24 KiB body → three 8 KiB chunks + terminal.
        let body = chunking_body(b'B', 24 * 1024);
        let req = post_request(Full::new(body));
        let _ = svc.oneshot(req).await.unwrap();

        let signed = slot.lock().unwrap().take().expect("captured");
        let wire = signed.into_body().collect().await.unwrap().to_bytes();

        // Three full data chunks + terminal. Each chunk is prefixed with its
        // hex size (8 KiB = 2000) and a chunk-signature header.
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
        // The "0" prefix overlaps with hex chunks ending in 0, so we just
        // assert at least one terminal occurrence.
        assert!(
            count_terminal >= 1,
            "expected at least one terminal chunk in wire body"
        );

        // Body must end with the terminal chunk format: "...\r\n\r\n".
        assert!(
            wire.ends_with(b"\r\n\r\n"),
            "wire body must end with terminal CRLF CRLF"
        );
    }

    #[tokio::test]
    async fn chunked_mode_uses_streaming_payload_in_signature() {
        // Same method/URI/headers, different bodies of the SAME size: the
        // signature should *differ* in chunked mode because each chunk is
        // signed. (The seed signature itself doesn't depend on body bytes —
        // it's signed with the literal STREAMING-... string — so any
        // signature mismatch comes from the chunk chain.) But the
        // *Authorization* header is the seed signature, which depends only
        // on headers (which match). So two same-length bodies produce the
        // same Authorization header but different on-wire bytes.
        async fn run_for(body_byte: u8) -> (String, Bytes) {
            let layer = chunking_layer("exampleservice", 1024, 8 * 1024).await;
            let (capture, slot) = capture_service();
            let svc = ServiceBuilder::new().layer(layer).service(capture);
            let req = post_request(Full::new(chunking_body(body_byte, 16 * 1024)));
            let _ = svc.oneshot(req).await.unwrap();
            let signed = slot.lock().unwrap().take().expect("captured");
            let auth = extract_header(&signed, "authorization").unwrap();
            let wire = signed.into_body().collect().await.unwrap().to_bytes();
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
