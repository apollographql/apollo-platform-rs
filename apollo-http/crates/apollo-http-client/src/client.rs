use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use apollo_opentelemetry::metrics::Clock;
use apollo_opentelemetry::tower::ServiceBuilderExt;
use bytes::Bytes;
use http_body_util::BodyExt as _;
use http_body_util::combinators::UnsyncBoxBody;
use hyper_util::client::legacy::connect::HttpConnector;
use opentelemetry::{Context as OtelContext, KeyValue};
use opentelemetry_semantic_conventions::attribute as semconv;
use tower::util::BoxCloneService;
use tower::{BoxError, Service, ServiceBuilder};

use crate::config::{HttpClientConfig, Protocol};
use crate::error::HttpClientError;
use crate::metrics::{HttpMetrics, RequestMetrics};
use crate::protocol::h1::H1Connector;
use crate::protocol::h2::H2Connector;
use crate::protocol::{
    HTTP_1_1, HTTP_2, HostSender, HttpBody, PoolKey, ProtocolVersionCell, default_port,
    normalize_method, span_port,
};
use crate::spans::HttpSpans;
use crate::tls::build_https_connector;
use apollo_http_shared::body::{BodySpanAttr, CountingBody};

/// Mutable state shared across [`HttpClient`] clones.
///
/// Pools are keyed by `(scheme, authority)` and created on first use via `make_sender`.
struct HttpClientState {
    pools: HashMap<PoolKey, HostSender>,
    make_sender: Box<dyn Fn(PoolKey) -> HostSender + Send>,
}

impl HttpClientState {
    /// Returns the [`HostSender`] for `key`, creating and caching it on first use.
    fn get_or_create(&mut self, key: PoolKey) -> HostSender {
        self.pools
            .entry(key.clone())
            .or_insert_with(|| (self.make_sender)(key))
            .clone()
    }
}

fn extract_pool_key(uri: &http::Uri) -> Result<PoolKey, HttpClientError> {
    match (uri.scheme().cloned(), uri.authority().cloned()) {
        (Some(scheme), Some(authority)) => Ok((scheme, authority)),
        _ => Err(HttpClientError::Request(
            format!("request URI must be absolute (scheme + host): \"{uri}\"").into(),
        )),
    }
}

/// Guards held until the response body is consumed, ensuring spans and metrics cover
/// the full response transfer per OTel HTTP semantic conventions.
struct ClientGuards {
    _span_cx: OtelContext,
    _req_metrics: RequestMetrics,
}

/// The inner service that handles connection pool dispatch, metrics, and span attribute recording.
///
/// The outer [`TracedLayer`] starts the span lazily on first poll. The span is attached as the
/// current context before this future's async block runs, so [`OtelContext::current()`] returns
/// the active span and header injection via [`inject_current_context`] propagates it.
#[derive(Clone)]
struct HttpClientDispatch {
    state: Arc<Mutex<HttpClientState>>,
    metrics: HttpMetrics,
    spans: HttpSpans,
    configured_protocol_version: &'static str,
}

type HttpClientDispatchFuture = Pin<
    Box<
        dyn Future<Output = Result<http::Response<UnsyncBoxBody<Bytes, BoxError>>, HttpClientError>>
            + Send,
    >,
>;

impl Service<http::Request<HttpBody>> for HttpClientDispatch {
    type Response = http::Response<UnsyncBoxBody<Bytes, BoxError>>;
    type Error = HttpClientError;
    type Future = HttpClientDispatchFuture;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: http::Request<HttpBody>) -> Self::Future {
        let state = self.state.clone();
        let metrics = self.metrics.clone();
        let spans = self.spans.clone();
        let protocol_version = ProtocolVersionCell::new(self.configured_protocol_version);

        Box::pin(async move {
            // TracedLayer wraps this future with LazySpanFuture, which starts the span and
            // attaches it before polling this block. OtelContext::current() returns the span,
            // and inject_current_context propagates it into the outgoing request headers.
            let span_cx = OtelContext::current();
            let (scheme, authority) = extract_pool_key(req.uri())?;
            let method = normalize_method(req.method());
            let server_address = authority.host().to_owned();
            let server_port = default_port(&scheme, &authority);
            let server_port_span = span_port(&scheme, &authority);
            let url_scheme = scheme.as_str().to_owned();
            let per_host = state.lock().unwrap().get_or_create((scheme, authority));

            let (mut req_metrics, req_body_size) = metrics.begin_request(
                method,
                &server_address,
                server_port,
                &url_scheme,
                protocol_version.clone(),
            );

            let req_span_attr = spans.request_body_size().then(|| {
                let attr = BodySpanAttr::new(semconv::HTTP_REQUEST_BODY_SIZE);
                attr.bind(span_cx.clone());
                attr
            });
            let req = req.map(|body| {
                CountingBody::new(
                    body,
                    req_body_size.clone(),
                    (),
                    protocol_version.clone(),
                    req_span_attr,
                )
                .boxed()
            });

            match per_host(req, protocol_version.clone())
                .await
                .map_err(HttpClientError::Request)
            {
                Ok(resp) => {
                    let status = resp.status();
                    let status_code = status.as_u16() as i64;
                    req_metrics.on_success(status);
                    req_body_size.set(KeyValue::new(
                        semconv::HTTP_RESPONSE_STATUS_CODE,
                        status_code,
                    ));
                    spans.on_response(
                        status,
                        &server_address,
                        server_port_span,
                        protocol_version.get(),
                        resp.headers(),
                    );

                    let resp_body_size = metrics.begin_response(
                        method,
                        &server_address,
                        server_port,
                        &url_scheme,
                        status_code,
                    );

                    let resp_span_attr = spans.response_body_size().then(|| {
                        let attr = BodySpanAttr::new(semconv::HTTP_RESPONSE_BODY_SIZE);
                        attr.bind(span_cx.clone());
                        attr
                    });
                    let guards = ClientGuards {
                        _span_cx: span_cx,
                        _req_metrics: req_metrics,
                    };
                    let response = resp.map(|body| {
                        CountingBody::new(
                            body,
                            resp_body_size,
                            guards,
                            protocol_version.clone(),
                            resp_span_attr,
                        )
                        .boxed_unsync()
                    });
                    Ok(response)
                }
                Err(e) => {
                    req_metrics.on_error();
                    req_body_size.set(KeyValue::new(semconv::ERROR_TYPE, "_OTHER"));
                    spans.on_error(&server_address, server_port_span, &e.to_string());
                    Err(e)
                }
            }
        })
    }
}

/// A Tower [`Service`] that sends HTTP requests to upstream services.
///
/// Create one per logical upstream, passing a `name` that labels all metrics emitted
/// for that upstream (as `pool.name`). The protocol is selected via [`HttpClientConfig`].
///
/// `HttpClient` is cheap to clone — all clones share the same underlying connections
/// and configuration.
///
/// # Example
/// ```rust,no_run
/// use apollo_http_client::{HttpClient, HttpClientConfig, HttpBody};
/// use http_body_util::{BodyExt, Empty};
/// use bytes::Bytes;
/// use tower::ServiceExt;
///
/// # #[tokio::main]
/// # async fn main() {
/// let config = HttpClientConfig::default();
/// let client = HttpClient::new("my-upstream", &config).expect("valid config");
///
/// let body: HttpBody = Empty::<Bytes>::new()
///     .map_err(|e: std::convert::Infallible| match e {})
///     .boxed();
/// let req = http::Request::builder()
///     .method("GET")
///     .uri("https://api.example.com/")
///     .body(body)
///     .unwrap();
///
/// let _resp = client.oneshot(req).await.expect("request ok");
/// # }
/// ```
///
/// [`Service`]: tower::Service
pub struct HttpClient {
    inner: BoxCloneService<
        http::Request<HttpBody>,
        http::Response<UnsyncBoxBody<Bytes, BoxError>>,
        HttpClientError,
    >,
}

impl Clone for HttpClient {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl HttpClient {
    /// Creates a new [`HttpClient`].
    ///
    /// `name` identifies this connection pool in metrics (e.g. `"auth-service"`).
    ///
    /// Returns [`HttpClientError::Build`] if the TLS connector cannot be constructed.
    pub fn new(name: &str, config: &HttpClientConfig) -> Result<Self, HttpClientError> {
        Self::with_clock(name, config, Clock::new())
    }

    /// Creates a new [`HttpClient`] with a custom clock. For testing only.
    #[doc(hidden)]
    pub fn with_clock(
        name: &str,
        config: &HttpClientConfig,
        clock: Clock,
    ) -> Result<Self, HttpClientError> {
        let mut http = HttpConnector::new();
        http.enforce_http(false);

        let https =
            build_https_connector(http, config.protocol, config.danger_accept_invalid_certs)
                .map_err(HttpClientError::Build)?;

        let connect_timeout = *config.connect_timeout;

        let configured_protocol_version = match config.protocol {
            Protocol::Http2 => HTTP_2,
            Protocol::Http1 | Protocol::Alpn => HTTP_1_1,
        };
        let metrics = HttpMetrics::new(
            name,
            clock,
            config.telemetry.metrics.request_body_size,
            config.telemetry.metrics.response_body_size,
            config.telemetry.metrics.url_scheme,
        );

        let conn_metrics = metrics.connection_metrics();
        let h1_connector = H1Connector::new(https.clone(), conn_metrics.clone(), connect_timeout);
        let h2_connector = H2Connector::new(
            https.clone(),
            conn_metrics.clone(),
            connect_timeout,
            *config.http2.keep_alive_interval,
            *config.http2.keep_alive_timeout,
            config.http2.keep_alive_while_idle,
        );
        let h1_max_idle = config.http1.pool_max_idle_per_host.get();
        let h1_idle_timeout = *config.http1.pool_idle_timeout;
        let h2_idle_timeout = *config.http2.connection_idle_timeout;

        let make_sender: Box<dyn Fn(PoolKey) -> HostSender + Send> = match config.protocol {
            Protocol::Http2 => Box::new(move |key| {
                crate::protocol::h2::new_sender(h2_connector.clone(), h2_idle_timeout, key)
            }),
            Protocol::Http1 => Box::new(move |key| {
                crate::protocol::h1::new_sender(
                    h1_connector.clone(),
                    h1_max_idle,
                    h1_idle_timeout,
                    key,
                )
            }),
            Protocol::Alpn => Box::new(move |key| {
                crate::protocol::alpn::new_sender(
                    h1_connector.clone(),
                    h1_max_idle,
                    h1_idle_timeout,
                    h2_connector.clone(),
                    h2_idle_timeout,
                    key,
                )
            }),
        };

        let spans = HttpSpans::new(config.telemetry.spans.clone());
        let dispatch = HttpClientDispatch {
            state: Arc::new(Mutex::new(HttpClientState {
                pools: HashMap::new(),
                make_sender,
            })),
            metrics,
            spans: spans.clone(),
            configured_protocol_version,
        };
        let service = ServiceBuilder::new()
            .traced(
                apollo_opentelemetry::default_instrumentation_scope!(),
                spans.make_span_fn(),
            )
            .http_client_propagation()
            .service(dispatch);
        let inner = BoxCloneService::new(service);

        Ok(Self { inner })
    }
}

impl Service<http::Request<HttpBody>> for HttpClient {
    type Response = http::Response<UnsyncBoxBody<Bytes, BoxError>>;
    type Error = HttpClientError;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    /// Sends an HTTP request to the URI specified in the request.
    ///
    /// The request URI must be absolute — it must include both a scheme (`http` or `https`)
    /// and a host. Path-only URIs (e.g. `"/v1/data"`) return
    /// [`HttpClientError::Request`](crate::HttpClientError::Request).
    fn call(&mut self, req: http::Request<HttpBody>) -> Self::Future {
        self.inner.call(req)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_opentelemetry_test::{TelemetryContext, assert_metrics_snapshot};
    use bytes::Bytes;
    use http_body_util::Full;
    use tower::ServiceExt as _;

    #[test]
    fn extract_pool_key_valid_uri() {
        let uri: http::Uri = "https://example.com/path".parse().unwrap();
        let (scheme, authority) = extract_pool_key(&uri).unwrap();
        assert_eq!(scheme, http::uri::Scheme::HTTPS);
        assert_eq!(authority.host(), "example.com");
    }

    #[test]
    fn extract_pool_key_relative_uri_returns_request_error() {
        let uri: http::Uri = "/path/only".parse().unwrap();
        let err = extract_pool_key(&uri).unwrap_err();
        assert!(matches!(err, HttpClientError::Request(_)));
        assert!(err.to_string().contains("absolute"));
    }

    #[test]
    fn new_with_default_config_succeeds() {
        let config = HttpClientConfig::default();
        assert!(HttpClient::new("test", &config).is_ok());
    }

    #[tokio::test]
    async fn records_error_metric_on_failed_request() {
        let ctx = TelemetryContext::new();

        let config: HttpClientConfig =
            apollo_configuration::parse_yaml("connect_timeout: 1s", &Default::default())
                .expect("valid config");

        let (clock, _mock) = Clock::mock();
        let client = HttpClient::with_clock("test-pool", &config, clock).expect("valid config");
        let req = http::Request::builder()
            .method(http::Method::GET)
            .uri("http://127.0.0.1:1")
            .body(
                Full::new(Bytes::new())
                    .map_err(|never: std::convert::Infallible| match never {})
                    .boxed(),
            )
            .unwrap();

        let _ = client.oneshot(req).await;

        assert_metrics_snapshot!(ctx, @r#"
        - name: http.client.active_requests
          description: Number of HTTP requests currently in flight
          unit: "{request}"
          data:
            type: Sum
            data_points:
              - attributes:
                  http.request.method: GET
                  pool.name: test-pool
                  server.address: 127.0.0.1
                  server.port: "1"
                value: 0
            is_monotonic: false
            temporality: Cumulative
        - name: http.client.request.duration
          description: Duration of HTTP client requests
          unit: s
          data:
            type: Histogram
            data_points:
              - attributes:
                  error.type: _OTHER
                  http.request.method: GET
                  network.protocol.version: "1.1"
                  pool.name: test-pool
                  server.address: 127.0.0.1
                  server.port: "1"
                count: 1
                sum: 0
                min: 0
                max: 0
                bounds:
                  - 0.005
                  - 0.01
                  - 0.025
                  - 0.05
                  - 0.075
                  - 0.1
                  - 0.25
                  - 0.5
                  - 0.75
                  - 1
                  - 2.5
                  - 5
                  - 7.5
                  - 10
                bucket_counts:
                  - 1
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
            temporality: Cumulative
        "#);
    }
}
