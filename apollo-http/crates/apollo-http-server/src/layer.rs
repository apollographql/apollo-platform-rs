//! HTTP server telemetry tower layer.
//!
//! The primary entry point is [`HttpServerTelemetryLayer`], which instruments requests with
//! OpenTelemetry spans and metrics following the HTTP semantic conventions.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use apollo_http_shared::body::{BodySpanAttr, CountingBody};
use apollo_http_shared::protocol::ProtocolVersionCell;
use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::metrics::{
    HistogramExt, RecordDurationGuard, TrackGuard, UpDownCounterExt,
};
use apollo_opentelemetry::tower::{MakeSpan, ServiceBuilderExt, TracedFuture, TracedService};
use bytes::Bytes;
use http::{HeaderMap, Request, Response, Version};
use http_body::{Body, Frame, SizeHint};
use opentelemetry::trace::SpanBuilder;
use opentelemetry::{Context as OtelContext, KeyValue};
use pin_project_lite::pin_project;
use tower::{BoxError, Layer, Service, ServiceBuilder};

use opentelemetry_semantic_conventions::attribute as semconv;

use crate::config::HttpServerTelemetryConfig;
use crate::metrics::{self, HttpServerMetrics};
use crate::spans;

pub use crate::spans::HttpRoute;

/// Span and metric guards created on first poll, kept alive until the response body is consumed.
pub(crate) struct ServerGuards {
    _span_cx: OtelContext,
    duration: RecordDurationGuard,
    _active: TrackGuard<i64>,
}

/// Response body type returned by the HTTP server telemetry layer.
#[derive(Debug)]
pub struct ServerResponseBody<B> {
    inner: CountingBody<B, ServerGuards>,
}

impl<B> Body for ServerResponseBody<B>
where
    B: Body<Data = Bytes> + Unpin,
    B::Error: Into<BoxError>,
{
    type Data = Bytes;
    type Error = BoxError;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        Pin::new(&mut self.get_mut().inner).poll_frame(cx)
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}

// Per-request telemetry state threaded from HttpServerTelemetryService::call through to
// ServerResponseService via request extensions.
#[derive(Clone)]
struct RequestTelemetryState {
    base_metric_attrs: Vec<KeyValue>,
    req_body_size: Option<u64>,
    protocol_version: &'static str,
    res_body_span_attr: Option<BodySpanAttr>,
}

/// Implements [`MakeSpan`] for HTTP server requests.
///
/// Reads per-request metadata from the request directly (method, scheme, host/port, route,
/// protocol version) and `req_body_size` from the [`RequestTelemetryState`] extension inserted
/// by [`HttpServerTelemetryService`].
#[derive(Clone)]
pub(crate) struct ServerMakeSpan {
    config: Arc<HttpServerTelemetryConfig>,
}

impl<B> MakeSpan<Request<B>> for ServerMakeSpan {
    fn make_span(&self, req: &Request<B>) -> SpanBuilder {
        let method = normalize_method(req.method());
        let original_method = if method == "_OTHER" {
            Some(req.method().as_str().to_owned())
        } else {
            None
        };
        let scheme = extract_scheme(req);
        let (host, port) = extract_host_port(req, scheme);
        let route = req.extensions().get::<HttpRoute>().map(|r| r.0.clone());
        let protocol_version = extract_protocol_version(req.version());
        // req_body_size is pre-computed during preprocessing and stored in extensions to avoid
        // re-reading the Content-Length header and re-checking config flags.
        let req_body_size = req
            .extensions()
            .get::<RequestTelemetryState>()
            .and_then(|s| s.req_body_size);
        spans::build_request_span(
            req,
            &self.config.spans,
            method,
            original_method,
            scheme,
            &host,
            port,
            &route,
            protocol_version,
            req_body_size,
        )
    }
}

/// Inner service that processes the response and wraps it in [`ServerResponseBody`].
///
/// Reads per-request state from request extensions (inserted by [`HttpServerTelemetryService`]).
#[derive(Clone)]
pub(crate) struct ServerResponseService<S> {
    inner: S,
    metrics: Arc<HttpServerMetrics>,
    config: Arc<HttpServerTelemetryConfig>,
}

impl<S, ReqBody, ResBody> Service<Request<ReqBody>> for ServerResponseService<S>
where
    S: Service<Request<ReqBody>, Response = Response<ResBody>>,
    S::Error: std::fmt::Display,
    ResBody: Body<Data = Bytes> + Unpin,
    ResBody::Error: Into<BoxError>,
{
    type Response = Response<ServerResponseBody<ResBody>>;
    type Error = S::Error;
    type Future = ServerResponseHandler<S::Future, ResBody>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, mut req: Request<ReqBody>) -> Self::Future {
        let state = req
            .extensions_mut()
            .remove::<RequestTelemetryState>()
            .expect("RequestTelemetryState missing from extensions; this is a bug in HttpServerTelemetryService");
        ServerResponseHandler {
            inner: self.inner.call(req),
            guards: None,
            config: Arc::clone(&self.config),
            metrics: Arc::clone(&self.metrics),
            base_metric_attrs: state.base_metric_attrs.into_boxed_slice(),
            protocol_version: state.protocol_version,
            res_body_span_attr: state.res_body_span_attr,
            _res: std::marker::PhantomData,
        }
    }
}

type InnerService<S> = TracedService<ServerResponseService<S>, ServerMakeSpan>;

/// Tower [`Layer`] that instruments HTTP servers with OpenTelemetry telemetry.
///
/// Records spans and metrics following the
/// [OpenTelemetry HTTP semantic conventions](https://opentelemetry.io/docs/specs/semconv/http/).
///
/// Prefer using [`ServiceBuilderExt::http_server_telemetry`](crate::ServiceBuilderExt::http_server_telemetry)
/// over constructing this directly.
#[derive(Clone)]
pub struct HttpServerTelemetryLayer {
    metrics: Arc<HttpServerMetrics>,
    config: Arc<HttpServerTelemetryConfig>,
}

impl HttpServerTelemetryLayer {
    /// Creates a new `HttpServerTelemetryLayer`.
    pub fn new(config: HttpServerTelemetryConfig) -> Self {
        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());
        Self {
            metrics: Arc::new(HttpServerMetrics::new(meter)),
            config: Arc::new(config),
        }
    }
}

impl<S> Layer<S> for HttpServerTelemetryLayer {
    type Service = HttpServerTelemetryService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        let response_svc = ServerResponseService {
            inner,
            metrics: Arc::clone(&self.metrics),
            config: Arc::clone(&self.config),
        };
        let make_span = ServerMakeSpan {
            config: Arc::clone(&self.config),
        };
        let traced = ServiceBuilder::new()
            .traced(default_instrumentation_scope!(), make_span)
            .service(response_svc);
        HttpServerTelemetryService {
            inner: traced,
            metrics: Arc::clone(&self.metrics),
            config: Arc::clone(&self.config),
        }
    }
}

/// Tower [`Service`] that instruments HTTP requests with OpenTelemetry telemetry.
///
/// This is typically created via [`HttpServerTelemetryLayer`] rather than constructed directly.
#[derive(Clone)]
pub struct HttpServerTelemetryService<S> {
    inner: InnerService<S>,
    metrics: Arc<HttpServerMetrics>,
    config: Arc<HttpServerTelemetryConfig>,
}

/// Future returned by [`HttpServerTelemetryService`].
///
/// Holds the request span open and drives metrics guard creation until the response body is
/// fully consumed. The type parameters are the inner service's future type `F` and the response
/// body type `ResBody`.
#[doc(hidden)]
pub type HttpServerTelemetryFuture<F, ResBody> = TracedFuture<ServerResponseHandler<F, ResBody>>;

impl<S, ReqBody, ResBody> Service<Request<ReqBody>> for HttpServerTelemetryService<S>
where
    S: Service<Request<CountingBody<ReqBody>>, Response = Response<ResBody>>,
    S::Error: std::fmt::Display,
    ReqBody: Body<Data = Bytes> + Unpin,
    ReqBody::Error: Into<BoxError>,
    ResBody: Body<Data = Bytes> + Unpin,
    ResBody::Error: Into<BoxError>,
{
    type Response = Response<ServerResponseBody<ResBody>>;
    type Error = S::Error;
    type Future = HttpServerTelemetryFuture<S::Future, ResBody>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Request<ReqBody>) -> Self::Future {
        let method = normalize_method(req.method());
        let scheme = extract_scheme(&req);
        let (host, port) = extract_host_port(&req, scheme);
        let route = req.extensions().get::<HttpRoute>().map(|r| r.0.clone());
        let protocol_version = extract_protocol_version(req.version());
        let req_body_size =
            if self.config.spans.request_body_size || self.config.metrics.request_body_size {
                extract_content_length(req.headers())
            } else {
                None
            };

        let metric_attrs =
            metrics::base_attrs(method, scheme, &host, port, &route, protocol_version);
        let req_body_guard = self
            .metrics
            .request_body_guard(&self.config.metrics, &metric_attrs);

        // Request body: context bound lazily in CountingBody::poll_frame on first data frame,
        // which is guaranteed to run inside TracedFuture::poll where the span is current.
        // If the handler never reads the body (bytes=0), no span attribute is written.
        let req_body_span_attr = self
            .config
            .spans
            .request_body_size
            .then(|| BodySpanAttr::new(semconv::HTTP_REQUEST_BODY_SIZE));
        // Response body: context bound proactively in ServerResponseHandler::poll so that
        // even empty bodies (no data frames) record http.response.body.size=0.
        let res_body_span_attr = self
            .config
            .spans
            .response_body_size
            .then(|| BodySpanAttr::new(semconv::HTTP_RESPONSE_BODY_SIZE));

        let (mut parts, body) = req.into_parts();
        parts.extensions.insert(RequestTelemetryState {
            base_metric_attrs: metric_attrs,
            req_body_size,
            protocol_version,
            res_body_span_attr: res_body_span_attr.clone(),
        });
        let counting_body = CountingBody::new(
            body,
            req_body_guard,
            (),
            ProtocolVersionCell::new(protocol_version),
            req_body_span_attr,
        );
        let req = Request::from_parts(parts, counting_body);

        self.inner.call(req)
    }
}

pin_project! {
    /// Inner future that creates metric guards on first poll, records response/error span
    /// attributes, and wraps the response body in [`CountingBody`].
    ///
    /// Runs inside [`TracedFuture`] which keeps the span attached as the current context,
    /// so [`OtelContext::current()`](opentelemetry::Context::current) returns the active
    /// span on every poll.
    #[doc(hidden)]
    pub struct ServerResponseHandler<F, ResBody> {
        #[pin]
        inner: F,
        guards: Option<ServerGuards>,
        config: Arc<HttpServerTelemetryConfig>,
        metrics: Arc<HttpServerMetrics>,
        base_metric_attrs: Box<[KeyValue]>,
        protocol_version: &'static str,
        res_body_span_attr: Option<BodySpanAttr>,
        // PhantomData to bind ResBody without storing it.
        _res: std::marker::PhantomData<fn() -> ResBody>,
    }
}

impl<F, ResBody, E> Future for ServerResponseHandler<F, ResBody>
where
    F: Future<Output = Result<Response<ResBody>, E>>,
    ResBody: Body<Data = Bytes> + Unpin,
    ResBody::Error: Into<BoxError>,
    E: std::fmt::Display,
{
    type Output = Result<Response<ServerResponseBody<ResBody>>, E>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();

        // TracedFuture attaches the span before polling us, so OtelContext::current()
        // returns the active span on the first poll.
        let guards = this.guards.get_or_insert_with(|| {
            let span_cx = OtelContext::current();
            let attrs = this.base_metric_attrs.to_vec();
            let active = this.metrics.active_requests.track(attrs.clone());
            let duration = this.metrics.request_duration.record_duration_on_drop(attrs);
            ServerGuards {
                _span_cx: span_cx,
                duration,
                _active: active,
            }
        });
        // Bind the response body span attr proactively so even empty bodies record
        // http.response.body.size=0. OnceLock ignores subsequent calls on re-polls.
        if let Some(attr) = this.res_body_span_attr.as_ref() {
            attr.bind(guards._span_cx.clone());
        }

        match this.inner.poll(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Ok(response)) => {
                let status = response.status();
                let status_code = status.as_u16() as i64;
                spans::record_response(&response, &this.config.spans, status, &mut guards.duration);

                let res_guard = this.metrics.response_body_guard(
                    &this.config.metrics,
                    this.base_metric_attrs,
                    status_code,
                );

                let guards = this.guards.take().expect("initialized above");
                let (parts, body) = response.into_parts();
                let counting_body = ServerResponseBody {
                    inner: CountingBody::new(
                        body,
                        res_guard,
                        guards,
                        ProtocolVersionCell::new(this.protocol_version),
                        this.res_body_span_attr.take(),
                    ),
                };
                Poll::Ready(Ok(Response::from_parts(parts, counting_body)))
            }
            Poll::Ready(Err(e)) => {
                spans::record_error(&e, &mut guards.duration);
                Poll::Ready(Err(e))
            }
        }
    }
}

// --- Private helpers ---

fn normalize_method(method: &http::Method) -> &'static str {
    match method.as_str() {
        "GET" => "GET",
        "HEAD" => "HEAD",
        "POST" => "POST",
        "PUT" => "PUT",
        "DELETE" => "DELETE",
        "CONNECT" => "CONNECT",
        "OPTIONS" => "OPTIONS",
        "TRACE" => "TRACE",
        "PATCH" => "PATCH",
        _ => "_OTHER",
    }
}

fn extract_scheme<B>(req: &Request<B>) -> &'static str {
    // Prefer the URI scheme for absolute-form requests (e.g. proxy requests).
    if let Some(scheme) = req.uri().scheme_str() {
        if scheme.eq_ignore_ascii_case("https") {
            return "https";
        }
        if scheme.eq_ignore_ascii_case("http") {
            return "http";
        }
    }
    // Fall back to the X-Forwarded-Proto header set by upstream proxies.
    if let Some(proto) = req
        .headers()
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        && proto.trim().eq_ignore_ascii_case("https")
    {
        return "https";
    }
    "http"
}

fn extract_host_port<B>(req: &Request<B>, scheme: &str) -> (Option<String>, Option<u16>) {
    // Prefer the URI authority (already parsed), fall back to the Host header.
    // Parsing the Host value as Authority handles IPv6 brackets, ports, and
    // all other edge cases uniformly.
    let authority = req.uri().authority().cloned().or_else(|| {
        req.headers()
            .get(http::header::HOST)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<http::uri::Authority>().ok())
    });

    let Some(authority) = authority else {
        return (None, None);
    };

    let host = authority.host().to_owned();
    let port = suppress_default_port(authority.port_u16(), scheme);
    (Some(host), port)
}

fn suppress_default_port(port: Option<u16>, scheme: &str) -> Option<u16> {
    match (port, scheme) {
        (Some(80), "http") | (Some(443), "https") => None,
        (p, _) => p,
    }
}

fn extract_protocol_version(version: Version) -> &'static str {
    match version {
        Version::HTTP_09 => "0.9",
        Version::HTTP_10 => "1.0",
        Version::HTTP_11 => "1.1",
        Version::HTTP_2 => "2",
        Version::HTTP_3 => "3",
        _ => "1.1",
    }
}

fn extract_content_length(headers: &HeaderMap) -> Option<u64> {
    headers
        .get(http::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ServiceBuilderExt;
    use apollo_configuration::parse_yaml;
    use apollo_opentelemetry_test::{TelemetryContext, assert_metric, assert_spans_snapshot};
    use bytes::Bytes;
    use http::{Request, Response, StatusCode};
    use http_body_util::Empty;
    use indoc::indoc;
    use tower::ServiceBuilder;

    fn default_config() -> HttpServerTelemetryConfig {
        HttpServerTelemetryConfig::default()
    }

    fn make_get_request() -> Request<Empty<Bytes>> {
        Request::builder()
            .method("GET")
            .uri("http://example.com/users")
            .header(http::header::HOST, "example.com")
            .body(Empty::new())
            .unwrap()
    }

    #[tokio::test]
    async fn test_basic_get_200() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .http_server_telemetry(default_config())
                .service(inner)
        });

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(make_get_request());

        let (_req, send) = handle.next_request().await.unwrap();
        send.send_response(Response::new(Empty::<Bytes>::new()));
        response_fut.await.unwrap();

        assert_spans_snapshot!(ctx, @r#"
        - name: GET
          span_kind: Server
          is_sampled: true
          attributes:
            http.request.method: GET
            http.response.status_code: "200"
            network.protocol.version: "1.1"
            server.address: example.com
            url.path: /users
            url.scheme: http
        "#);
    }

    #[tokio::test]
    async fn test_5xx_sets_error_status() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .http_server_telemetry(default_config())
                .service(inner)
        });

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(make_get_request());

        let (_req, send) = handle.next_request().await.unwrap();
        send.send_response(
            Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(Empty::<Bytes>::new())
                .unwrap(),
        );
        response_fut.await.unwrap();

        assert_spans_snapshot!(ctx, @r#"
        - name: GET
          span_kind: Server
          is_sampled: true
          attributes:
            error.type: "500"
            http.request.method: GET
            http.response.status_code: "500"
            network.protocol.version: "1.1"
            server.address: example.com
            url.path: /users
            url.scheme: http
          status: Error
        "#);
    }

    #[tokio::test]
    async fn test_4xx_sets_error_type_but_not_error_status() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .http_server_telemetry(default_config())
                .service(inner)
        });

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(make_get_request());

        let (_req, send) = handle.next_request().await.unwrap();
        send.send_response(
            Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Empty::<Bytes>::new())
                .unwrap(),
        );
        response_fut.await.unwrap();

        assert_spans_snapshot!(ctx, @r#"
        - name: GET
          span_kind: Server
          is_sampled: true
          attributes:
            error.type: "404"
            http.request.method: GET
            http.response.status_code: "404"
            network.protocol.version: "1.1"
            server.address: example.com
            url.path: /users
            url.scheme: http
        "#);
    }

    #[tokio::test]
    async fn test_transport_error_sets_error_status() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(
            |inner: tower_test::mock::Mock<
                Request<CountingBody<Empty<Bytes>>>,
                Response<Empty<Bytes>>,
            >| {
                ServiceBuilder::new()
                    .http_server_telemetry(default_config())
                    .service(inner)
            },
        );

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(make_get_request());

        let (_req, send) = handle.next_request().await.unwrap();
        send.send_error("connection reset");
        let err = response_fut.await.expect_err("expected error response");
        assert_eq!(err.to_string(), "connection reset");

        assert_spans_snapshot!(ctx, @r#"
        - name: GET
          span_kind: Server
          is_sampled: true
          attributes:
            error.type: _OTHER
            http.request.method: GET
            network.protocol.version: "1.1"
            server.address: example.com
            url.path: /users
            url.scheme: http
          status: "Error: connection reset"
        "#);
    }

    #[tokio::test]
    async fn test_http_route_extension() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .http_server_telemetry(default_config())
                .service(inner)
        });

        let mut req = make_get_request();
        req.extensions_mut().insert(HttpRoute("/users/{id}".into()));

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(req);

        let (_req, send) = handle.next_request().await.unwrap();
        send.send_response(Response::new(Empty::<Bytes>::new()));
        response_fut.await.unwrap();

        assert_spans_snapshot!(ctx, @r#"
        - name: "GET /users/{id}"
          span_kind: Server
          is_sampled: true
          attributes:
            http.request.method: GET
            http.response.status_code: "200"
            http.route: "/users/{id}"
            network.protocol.version: "1.1"
            server.address: example.com
            url.path: /users
            url.scheme: http
        "#);
    }

    #[tokio::test]
    async fn test_non_standard_method() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .http_server_telemetry(default_config())
                .service(inner)
        });

        let req = Request::builder()
            .method("PROPFIND")
            .uri("http://example.com/files")
            .header(http::header::HOST, "example.com")
            .body(Empty::<Bytes>::new())
            .unwrap();

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(req);

        let (_req, send) = handle.next_request().await.unwrap();
        send.send_response(Response::new(Empty::<Bytes>::new()));
        response_fut.await.unwrap();

        assert_spans_snapshot!(ctx, @r#"
        - name: HTTP
          span_kind: Server
          is_sampled: true
          attributes:
            http.request.method: _OTHER
            http.request.method_original: PROPFIND
            http.response.status_code: "200"
            network.protocol.version: "1.1"
            server.address: example.com
            url.path: /files
            url.scheme: http
        "#);
    }

    #[tokio::test]
    async fn test_url_query_captured_when_opted_in() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .http_server_telemetry(
                    parse_yaml(
                        indoc! {"
                        spans:
                          url_query: true
                    "},
                        &Default::default(),
                    )
                    .unwrap(),
                )
                .service(inner)
        });

        let req = Request::builder()
            .method("GET")
            .uri("http://example.com/search?q=hello")
            .header(http::header::HOST, "example.com")
            .body(Empty::<Bytes>::new())
            .unwrap();

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(req);
        let (_req, send) = handle.next_request().await.unwrap();
        send.send_response(Response::new(Empty::<Bytes>::new()));
        response_fut.await.unwrap();

        assert_spans_snapshot!(ctx, @r#"
        - name: GET
          span_kind: Server
          is_sampled: true
          attributes:
            http.request.method: GET
            http.response.status_code: "200"
            network.protocol.version: "1.1"
            server.address: example.com
            url.path: /search
            url.query: q=hello
            url.scheme: http
        "#);
    }

    #[tokio::test]
    async fn test_span_body_sizes() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .http_server_telemetry(
                    parse_yaml(
                        indoc! {"
                        spans:
                          request_body_size: true
                          response_body_size: true
                    "},
                        &Default::default(),
                    )
                    .unwrap(),
                )
                .service(inner)
        });

        let req = Request::builder()
            .method("POST")
            .uri("http://example.com/data")
            .header(http::header::HOST, "example.com")
            .header(http::header::CONTENT_LENGTH, "42")
            .body(Empty::<Bytes>::new())
            .unwrap();

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(req);
        let (_req, send) = handle.next_request().await.unwrap();
        send.send_response(
            Response::builder()
                .header(http::header::CONTENT_LENGTH, "100")
                .body(Empty::<Bytes>::new())
                .unwrap(),
        );
        response_fut.await.unwrap();

        assert_spans_snapshot!(ctx, @r#"
        - name: POST
          span_kind: Server
          is_sampled: true
          attributes:
            http.request.body.size: "42"
            http.request.method: POST
            http.response.body.size: "0"
            http.response.status_code: "200"
            network.protocol.version: "1.1"
            server.address: example.com
            url.path: /data
            url.scheme: http
        "#);
    }

    // tower_test::mock drives the inner service from outside the service call, so the span is
    // not current when we manually consume the body in test code. Use service_fn instead so
    // the body is consumed inside the handler future, where TracedFuture has the span attached.
    #[tokio::test]
    async fn test_request_body_size_uses_actual_bytes() {
        use http_body_util::{BodyExt, Full};
        use tower::ServiceExt;

        let ctx = TelemetryContext::new();

        let inner = tower::service_fn(|req: Request<CountingBody<Full<Bytes>>>| async move {
            req.into_body().collect().await?;
            Ok::<_, tower::BoxError>(Response::new(Empty::<Bytes>::new()))
        });

        let svc = ServiceBuilder::new()
            .http_server_telemetry(
                parse_yaml(
                    indoc! {"
                    spans:
                      request_body_size: true
                "},
                    &Default::default(),
                )
                .unwrap(),
            )
            .service(inner);

        // No Content-Length header — body size must come from actual bytes counted by
        // CountingBody, not from the header.
        let req = Request::builder()
            .method("POST")
            .uri("http://example.com/data")
            .header(http::header::HOST, "example.com")
            .body(Full::new(Bytes::from("hello world")))
            .unwrap();

        svc.oneshot(req).await.unwrap();

        assert_spans_snapshot!(ctx, @r#"
        - name: POST
          span_kind: Server
          is_sampled: true
          attributes:
            http.request.body.size: "11"
            http.request.method: POST
            http.response.status_code: "200"
            network.protocol.version: "1.1"
            server.address: example.com
            url.path: /data
            url.scheme: http
        "#);
    }

    #[tokio::test]
    async fn test_metric_body_sizes() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .http_server_telemetry(
                    parse_yaml(
                        indoc! {"
                        metrics:
                          request_body_size: true
                          response_body_size: true
                    "},
                        &Default::default(),
                    )
                    .unwrap(),
                )
                .service(inner)
        });

        let req = Request::builder()
            .method("POST")
            .uri("http://example.com/data")
            .header(http::header::HOST, "example.com")
            .body(Empty::<Bytes>::new())
            .unwrap();

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(req);
        let (req, send) = handle.next_request().await.unwrap();
        drop(req); // drop the CountingBody-wrapped request so the metric records
        send.send_response(Response::new(Empty::<Bytes>::new()));
        response_fut.await.unwrap();

        assert_metric!(ctx, "http.server.request.body.size", count: 1,
            "http.request.method" = "POST",
            "url.scheme" = "http",
            "server.address" = "example.com",
            "network.protocol.version" = "1.1"
        );
        assert_metric!(ctx, "http.server.response.body.size", count: 1,
            "http.request.method" = "POST",
            "url.scheme" = "http",
            "server.address" = "example.com",
            "network.protocol.version" = "1.1",
            "http.response.status_code" = 200_i64
        );
    }

    #[tokio::test]
    async fn test_client_address_extension() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .http_server_telemetry(default_config())
                .service(inner)
        });

        let mut req = make_get_request();
        req.extensions_mut().insert(crate::HttpConnectionInfo {
            client_address: Some("203.0.113.1".parse().unwrap()),
            client_port: None,
            peer_address: Some("203.0.113.1".parse().unwrap()),
            peer_port: Some(54321),
        });

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(req);
        let (_req, send) = handle.next_request().await.unwrap();
        send.send_response(Response::new(Empty::<Bytes>::new()));
        response_fut.await.unwrap();

        assert_spans_snapshot!(ctx, @r#"
        - name: GET
          span_kind: Server
          is_sampled: true
          attributes:
            client.address: 203.0.113.1
            http.request.method: GET
            http.response.status_code: "200"
            network.protocol.version: "1.1"
            server.address: example.com
            url.path: /users
            url.scheme: http
        "#);
    }

    #[tokio::test]
    async fn test_network_local_and_transport_attrs() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .http_server_telemetry(
                    parse_yaml(
                        indoc! {"
                        spans:
                          network_local_address: \"0.0.0.0\"
                          network_local_port: 8080
                          network_transport: true
                    "},
                        &Default::default(),
                    )
                    .unwrap(),
                )
                .service(inner)
        });

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(make_get_request());
        let (_req, send) = handle.next_request().await.unwrap();
        send.send_response(Response::new(Empty::<Bytes>::new()));
        response_fut.await.unwrap();

        assert_spans_snapshot!(ctx, @r#"
        - name: GET
          span_kind: Server
          is_sampled: true
          attributes:
            http.request.method: GET
            http.response.status_code: "200"
            network.local.address: 0.0.0.0
            network.local.port: "8080"
            network.protocol.version: "1.1"
            network.transport: tcp
            server.address: example.com
            url.path: /users
            url.scheme: http
        "#);
    }

    #[tokio::test]
    async fn test_connection_info_opt_in_attrs() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .http_server_telemetry(
                    parse_yaml(
                        indoc! {"
                        spans:
                          client_port: true
                          network_peer_address: true
                          network_peer_port: true
                    "},
                        &Default::default(),
                    )
                    .unwrap(),
                )
                .service(inner)
        });

        let mut req = make_get_request();
        req.extensions_mut().insert(crate::HttpConnectionInfo {
            client_address: Some("203.0.113.1".parse().unwrap()),
            client_port: Some(54321),
            peer_address: Some("10.0.0.1".parse().unwrap()),
            peer_port: Some(54321),
        });

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(req);
        let (_req, send) = handle.next_request().await.unwrap();
        send.send_response(Response::new(Empty::<Bytes>::new()));
        response_fut.await.unwrap();

        assert_spans_snapshot!(ctx, @r#"
        - name: GET
          span_kind: Server
          is_sampled: true
          attributes:
            client.address: 203.0.113.1
            client.port: "54321"
            http.request.method: GET
            http.response.status_code: "200"
            network.peer.address: 10.0.0.1
            network.peer.port: "54321"
            network.protocol.version: "1.1"
            server.address: example.com
            url.path: /users
            url.scheme: http
        "#);
    }

    #[tokio::test]
    async fn test_header_capture() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .http_server_telemetry(
                    parse_yaml(
                        indoc! {"
                        spans:
                          request_headers:
                            - content-type
                          response_headers:
                            - content-type
                    "},
                        &Default::default(),
                    )
                    .unwrap(),
                )
                .service(inner)
        });

        let req = Request::builder()
            .method("POST")
            .uri("http://example.com/data")
            .header(http::header::HOST, "example.com")
            .header(http::header::CONTENT_TYPE, "application/json")
            .body(Empty::<Bytes>::new())
            .unwrap();

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(req);
        let (_req, send) = handle.next_request().await.unwrap();
        send.send_response(
            Response::builder()
                .header(http::header::CONTENT_TYPE, "application/json")
                .body(Empty::<Bytes>::new())
                .unwrap(),
        );
        response_fut.await.unwrap();

        assert_spans_snapshot!(ctx, @r#"
        - name: POST
          span_kind: Server
          is_sampled: true
          attributes:
            http.request.header.content-type: "[\"application/json\"]"
            http.request.method: POST
            http.response.header.content-type: "[\"application/json\"]"
            http.response.status_code: "200"
            network.protocol.version: "1.1"
            server.address: example.com
            url.path: /data
            url.scheme: http
        "#);
    }

    #[tokio::test]
    async fn test_active_requests_metric() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .http_server_telemetry(default_config())
                .service(inner)
        });

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(make_get_request());

        let (_req, send) = handle.next_request().await.unwrap();
        send.send_response(Response::new(Empty::<Bytes>::new()));
        response_fut.await.unwrap();

        // active_requests ends at 0 (incremented on start, decremented on drop)
        assert_metric!(
            ctx,
            "http.server.active_requests",
            "http.request.method" = "GET",
            "url.scheme" = "http",
            "server.address" = "example.com",
            "network.protocol.version" = "1.1"
        );
        // duration histogram recorded exactly once
        assert_metric!(ctx, "http.server.request.duration", count: 1,
            "http.request.method" = "GET",
            "url.scheme" = "http",
            "server.address" = "example.com",
            "network.protocol.version" = "1.1",
            "http.response.status_code" = 200_i64
        );
    }

    #[tokio::test]
    async fn test_https_scheme_from_forwarded_proto() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .http_server_telemetry(default_config())
                .service(inner)
        });

        let req = Request::builder()
            .method("GET")
            .uri("/api")
            .header(http::header::HOST, "example.com")
            .header("x-forwarded-proto", "https")
            .body(Empty::<Bytes>::new())
            .unwrap();

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(req);
        let (_req, send) = handle.next_request().await.unwrap();
        send.send_response(Response::new(Empty::<Bytes>::new()));
        response_fut.await.unwrap();

        assert_spans_snapshot!(ctx, @r#"
        - name: GET
          span_kind: Server
          is_sampled: true
          attributes:
            http.request.method: GET
            http.response.status_code: "200"
            network.protocol.version: "1.1"
            server.address: example.com
            url.path: /api
            url.scheme: https
        "#);
    }

    #[tokio::test]
    async fn test_non_default_port() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .http_server_telemetry(default_config())
                .service(inner)
        });

        let req = Request::builder()
            .method("GET")
            .uri("http://example.com:8080/api")
            .header(http::header::HOST, "example.com:8080")
            .body(Empty::<Bytes>::new())
            .unwrap();

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(req);
        let (_req, send) = handle.next_request().await.unwrap();
        send.send_response(Response::new(Empty::<Bytes>::new()));
        response_fut.await.unwrap();

        assert_spans_snapshot!(ctx, @r#"
        - name: GET
          span_kind: Server
          is_sampled: true
          attributes:
            http.request.method: GET
            http.response.status_code: "200"
            network.protocol.version: "1.1"
            server.address: example.com
            server.port: "8080"
            url.path: /api
            url.scheme: http
        "#);
    }
}
