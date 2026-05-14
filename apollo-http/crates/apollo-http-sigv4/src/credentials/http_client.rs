//! Adapter exposing [`apollo_http_client::HttpClient`] as an AWS Smithy
//! [`HttpClient`].
//!
//! Used internally to route credential-resolution traffic (STS, IMDS, SSO)
//! through the platform's standard outbound HTTP layer so it picks up OTel
//! metrics and spans alongside the data path.

use std::fmt;
use std::pin::Pin;
use std::task::{Context, Poll};

use apollo_http_client::{HttpBody, HttpClient as ApolloHttpClient, HttpClientError};
use aws_smithy_runtime_api::client::http::{
    HttpClient, HttpConnector, HttpConnectorFuture, HttpConnectorSettings, SharedHttpConnector,
};
use aws_smithy_runtime_api::client::orchestrator::{HttpRequest, HttpResponse};
use aws_smithy_runtime_api::client::result::ConnectorError;
use aws_smithy_runtime_api::client::runtime_components::RuntimeComponents;
use aws_smithy_types::body::SdkBody;
use bytes::Bytes;
use http_body::{Body, Frame, SizeHint};
use http_body_util::BodyExt as _;
use http_body_util::combinators::UnsyncBoxBody;
use sync_wrapper::SyncWrapper;
use tower::{BoxError, Service};

/// AWS Smithy [`HttpClient`] backed by an [`apollo_http_client::HttpClient`].
///
/// The wrapped client supplies TLS, pooling, timeouts, and the standard
/// outbound OTel metrics and spans. The per-request `connect_timeout` and
/// `read_timeout` carried by [`HttpConnectorSettings`] are ignored —
/// timeouts come from the [`apollo_http_client::HttpClientConfig`] used to
/// build the wrapped client.
#[derive(Clone)]
pub(crate) struct SmithyHttpClientAdapter {
    inner: ApolloHttpClient,
}

impl SmithyHttpClientAdapter {
    /// Wraps a pre-built [`apollo_http_client::HttpClient`].
    pub(crate) fn new(client: ApolloHttpClient) -> Self {
        Self { inner: client }
    }
}

impl fmt::Debug for SmithyHttpClientAdapter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SmithyHttpClientAdapter").finish()
    }
}

impl HttpClient for SmithyHttpClientAdapter {
    fn http_connector(
        &self,
        _settings: &HttpConnectorSettings,
        _components: &RuntimeComponents,
    ) -> SharedHttpConnector {
        SharedHttpConnector::new(Connector {
            inner: self.inner.clone(),
        })
    }
}

#[derive(Clone)]
struct Connector {
    inner: ApolloHttpClient,
}

impl fmt::Debug for Connector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connector").finish()
    }
}

impl HttpConnector for Connector {
    fn call(&self, request: HttpRequest) -> HttpConnectorFuture {
        let mut client = self.inner.clone();
        let request = match sdk_request_to_http(request) {
            Ok(r) => r,
            Err(err) => return HttpConnectorFuture::ready(Err(ConnectorError::user(err))),
        };
        // Dispatch synchronously and capture only the returned `'static`
        // future. apollo-http-client's `poll_ready` always returns
        // `Ready(Ok(()))` (no backpressure), so calling `Service::call`
        // directly is sound. Doing it inside the async block would let
        // inference promote the body's trait-object lifetime into an HRTB
        // that fails to match the client's `'static` `Service` impl.
        let fut = client.call(request);
        HttpConnectorFuture::new(async move {
            let response = fut.await.map_err(map_transport_error)?;
            Ok(http_response_to_sdk(response))
        })
    }
}

/// Translate a Smithy [`HttpRequest`] (carrying an [`SdkBody`]) into an
/// [`http::Request`] with the body type that [`apollo_http_client::HttpClient`]
/// accepts. Both bodies are byte streams over `Bytes`; the wrapper is a
/// thin error remap rather than a buffer.
fn sdk_request_to_http(request: HttpRequest) -> Result<http::Request<HttpBody>, BoxError> {
    let request: http::Request<SdkBody> = request.try_into_http1x()?;
    Ok(request.map(|body| SdkBodyAdapter(body).boxed()))
}

/// Translate the response from [`apollo_http_client::HttpClient`] into a
/// Smithy [`HttpResponse`]. The response body is wrapped in [`SyncWrapper`]
/// so it can satisfy `SdkBody`'s `Send + Sync` requirement without
/// materialisation — apollo-http-client's response body is `Send`-only
/// because hyper's underlying `Incoming` body is not `Sync`.
fn http_response_to_sdk(response: http::Response<UnsyncBoxBody<Bytes, BoxError>>) -> HttpResponse {
    let response = response.map(|body| SdkBody::from_body_1_x(SyncResponseBody::new(body)));
    response
        .try_into()
        // apollo-http-client produces standard HTTP status codes in the
        // 100-999 range, which always satisfy Smithy's `try_from`.
        .expect("apollo-http-client status codes always convert to a Smithy HttpResponse")
}

/// Translate `HttpClientError` into the closest matching `ConnectorError`.
/// Connection-establishment failures are reported as `never_connected` so
/// the SDK retry policy knows the request was not observed by the server.
fn map_transport_error(err: HttpClientError) -> ConnectorError {
    match err {
        HttpClientError::ConnectionTimeout => ConnectorError::timeout(err.into()).never_connected(),
        HttpClientError::Transport { .. }
        | HttpClientError::Handshake { .. }
        | HttpClientError::ProxyTunnel { .. } => ConnectorError::io(err.into()).never_connected(),
        HttpClientError::Build { .. }
        | HttpClientError::InvalidUri { .. }
        | HttpClientError::InvalidConfig { .. } => ConnectorError::user(err.into()),
        HttpClientError::Request { .. } => ConnectorError::io(err.into()),
        // `HttpClientError` is `#[non_exhaustive]`. Future variants surface as
        // generic transport errors until classified.
        _ => ConnectorError::other(err.into(), None),
    }
}

/// Re-emits an [`SdkBody`] as a `Body` with `Error = BoxError`. `SdkBody`'s
/// error type is structurally identical to `BoxError` but Rust's type
/// inference does not always relate them across closures — this newtype
/// gives the type checker an unambiguous concrete adapter.
struct SdkBodyAdapter(SdkBody);

impl Body for SdkBodyAdapter {
    type Data = Bytes;
    type Error = BoxError;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, BoxError>>> {
        // SdkBody is Unpin, so pinning via &mut is sound.
        Pin::new(&mut self.0).poll_frame(cx).map_err(Into::into)
    }

    fn is_end_stream(&self) -> bool {
        self.0.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.0.size_hint()
    }
}

/// Wraps an `UnsyncBoxBody` in a [`SyncWrapper`] so the resulting `Body`
/// satisfies `Send + Sync` without buffering. `SyncWrapper` is sound here
/// because the wrapped body is only ever reached through `&mut self`,
/// which already implies exclusive access.
struct SyncResponseBody {
    inner: SyncWrapper<UnsyncBoxBody<Bytes, BoxError>>,
}

impl SyncResponseBody {
    fn new(body: UnsyncBoxBody<Bytes, BoxError>) -> Self {
        Self {
            inner: SyncWrapper::new(body),
        }
    }
}

impl Body for SyncResponseBody {
    type Data = Bytes;
    type Error = BoxError;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, BoxError>>> {
        // UnsyncBoxBody holds Pin<Box<...>> internally and is Unpin.
        Pin::new(self.inner.get_mut()).poll_frame(cx)
    }

    // `is_end_stream` and `size_hint` take `&self`, but `SyncWrapper` only
    // exposes the inner body through `&mut`. We accept the conservative
    // defaults (`false` and `SizeHint::default()`); the body still drains
    // correctly, the consumer just receives no early end-of-stream hint.
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;

    use apollo_http_client::HttpClientConfig;
    use aws_smithy_async::time::SystemTimeSource;
    use aws_smithy_runtime_api::client::runtime_components::RuntimeComponentsBuilder;
    use axum::Router;
    use axum::body::Body as AxumBody;
    use axum::extract::Request as AxumRequest;
    use axum::http::StatusCode;
    use axum::routing::post;
    use futures::stream;
    use http_body_util::{BodyExt as _, StreamBody};

    use super::*;

    async fn spawn_server(router: Router) -> SocketAddr {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });
        addr
    }

    fn adapter() -> SmithyHttpClientAdapter {
        let client =
            ApolloHttpClient::new(&HttpClientConfig::default()).expect("build apollo http client");
        SmithyHttpClientAdapter::new(client)
    }

    fn runtime_components() -> RuntimeComponents {
        RuntimeComponentsBuilder::for_tests()
            .with_time_source(Some(SystemTimeSource::new()))
            .build()
            .expect("runtime components")
    }

    fn smithy_post(uri: String, body: SdkBody) -> HttpRequest {
        let req = http::Request::builder()
            .method(http::Method::POST)
            .uri(uri)
            .body(body)
            .expect("build request");
        HttpRequest::try_from(req).expect("convert request")
    }

    async fn collect_body(body: SdkBody) -> Vec<u8> {
        body.collect()
            .await
            .expect("collect body")
            .to_bytes()
            .to_vec()
    }

    /// Round-trip: a POST through the adapter delivers the request body to
    /// the server and surfaces the response body unchanged.
    #[tokio::test]
    async fn round_trip_request_and_response() {
        let router = Router::new().route(
            "/",
            post(|req: AxumRequest| async move {
                let body = req
                    .into_body()
                    .collect()
                    .await
                    .expect("read body")
                    .to_bytes();
                assert_eq!(body.as_ref(), b"ping");
                (StatusCode::OK, "pong")
            }),
        );
        let addr = spawn_server(router).await;

        let adapter = adapter();
        let connector =
            adapter.http_connector(&HttpConnectorSettings::default(), &runtime_components());

        let request = smithy_post(format!("http://{addr}/"), SdkBody::from("ping"));
        let response = connector.call(request).await.expect("response");

        assert_eq!(response.status().as_u16(), 200);
        assert_eq!(collect_body(response.into_body()).await, b"pong");
    }

    /// Multi-frame request body translation: an `SdkBody` carrying several
    /// frames is forwarded to the server with all bytes intact.
    #[tokio::test]
    async fn request_body_translation_preserves_frames() {
        let router = Router::new().route(
            "/",
            post(|req: AxumRequest| async move {
                let bytes = req
                    .into_body()
                    .collect()
                    .await
                    .expect("read body")
                    .to_bytes();
                (StatusCode::OK, bytes)
            }),
        );
        let addr = spawn_server(router).await;

        let frames = stream::iter(vec![
            Ok::<_, std::convert::Infallible>(Frame::data(Bytes::from_static(b"hello "))),
            Ok(Frame::data(Bytes::from_static(b"world"))),
        ]);
        let sdk_body = SdkBody::from_body_1_x(StreamBody::new(frames));

        let adapter = adapter();
        let connector =
            adapter.http_connector(&HttpConnectorSettings::default(), &runtime_components());

        let request = smithy_post(format!("http://{addr}/"), sdk_body);
        let response = connector.call(request).await.expect("response");

        assert_eq!(collect_body(response.into_body()).await, b"hello world");
    }

    /// Multi-frame response body translation: the server returns a streamed
    /// body, the client reads the concatenated bytes back through the adapter.
    #[tokio::test]
    async fn response_body_translation_preserves_frames() {
        let router = Router::new().route(
            "/",
            post(|_req: AxumRequest| async move {
                let body = AxumBody::from_stream(stream::iter(vec![
                    Ok::<_, std::convert::Infallible>(Bytes::from_static(b"foo")),
                    Ok(Bytes::from_static(b"bar")),
                    Ok(Bytes::from_static(b"baz")),
                ]));
                http::Response::builder()
                    .status(StatusCode::OK)
                    .body(body)
                    .expect("response")
            }),
        );
        let addr = spawn_server(router).await;

        let adapter = adapter();
        let connector =
            adapter.http_connector(&HttpConnectorSettings::default(), &runtime_components());

        let request = smithy_post(format!("http://{addr}/"), SdkBody::empty());
        let response = connector.call(request).await.expect("response");

        assert_eq!(collect_body(response.into_body()).await, b"foobarbaz");
    }

    /// A connection that cannot be established surfaces as a `ConnectorError`
    /// the SDK can classify and retry. Port 1 is reliably unreachable.
    #[tokio::test]
    async fn connection_refusal_propagates_as_connector_error() {
        let adapter = adapter();
        let connector =
            adapter.http_connector(&HttpConnectorSettings::default(), &runtime_components());
        let request = smithy_post("http://127.0.0.1:1/".into(), SdkBody::empty());

        let err = connector.call(request).await.expect_err("expected error");
        assert!(err.is_io(), "expected io error, got {err:?}");
    }
}
