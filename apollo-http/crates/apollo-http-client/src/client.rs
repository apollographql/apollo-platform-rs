use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use apollo_opentelemetry::metrics::Clock;
use apollo_opentelemetry::tower::ServiceBuilderExt as _;
use bytes::Bytes;
use http_body_util::BodyExt as _;
use http_body_util::combinators::UnsyncBoxBody;
use hyper_util::client::legacy::connect::HttpConnector;
use opentelemetry::{Context as OtelContext, KeyValue};
use opentelemetry_semantic_conventions::attribute as semconv;
use tower::util::BoxCloneSyncService;
use tower::{BoxError, Service, ServiceBuilder};

use crate::config::{HttpClientConfig, Protocol};
use crate::error::HttpClientError;
use crate::metrics::{HttpMetrics, RequestMetrics};
use crate::protocol::h1::H1Connector;
use crate::protocol::h2::H2Connector;
use crate::protocol::{HostSender, HttpBody, PoolKey, ProtocolVersionCell};
use crate::spans::HttpSpans;
use crate::tls::build_https_connector;
use apollo_http_shared::body::{BodySpanAttr, CountingBody};

/// Mutable state shared across [`HttpClient`] clones.
struct HttpClientState {
    pools: HashMap<PoolKey, HostSender>,
    // `Sync` is required so `HttpClientState` (and transitively the
    // `BoxCloneSyncService` wrapping the dispatch service) satisfies
    // `Sync` — which is what makes `HttpClient: Sync`.
    make_sender: Box<dyn Fn(PoolKey) -> HostSender + Send + Sync>,
}

impl HttpClientState {
    /// Returns the [`HostSender`] for `key`, creating and caching it on first use.
    fn get_or_create(&mut self, key: PoolKey) -> HostSender {
        self.pools
            .entry(key)
            .or_insert_with_key(|key| (self.make_sender)(key.clone()))
            .clone()
    }
}

fn extract_pool_key(uri: &http::Uri) -> Result<PoolKey, HttpClientError> {
    match (uri.scheme().cloned(), uri.authority().cloned()) {
        (Some(scheme), Some(authority)) => Ok((scheme, authority)),
        _ => {
            // Produce an http::Error by parsing an invalid (empty) URI — the
            // error type is opaque and has no public constructor, so this is
            // the only way to obtain one for a missing scheme/authority.
            let err: http::uri::InvalidUri = http::Uri::try_from("").unwrap_err();
            Err(HttpClientError::InvalidUri { source: err.into() })
        }
    }
}

/// Server-attribute values passed into the metric and span helpers for a single
/// HTTP request.
struct ResolvedTarget {
    /// Value for the `server.address` attribute. For TCP this is the URI host;
    /// for UDS it is the decoded socket path.
    address: String,
    /// Port to report in metric attributes. `None` for transports without a port
    /// (e.g. UDS); otherwise the URI port or the scheme's default.
    metric_port: Option<i64>,
    /// Port to report in span attributes. `None` for transports without a port
    /// or when the port equals the scheme's default — the OTel span semconv
    /// suppresses default ports.
    span_port: Option<i64>,
}

/// Returns a [`HostSender`] that fails every dispatched request with
/// [`HttpClientError::UnsupportedScheme`]. Wired as the unix-scheme sender
/// in non-Unix builds.
#[cfg(not(unix))]
fn unsupported_scheme_sender() -> HostSender {
    Arc::new(|_, _| {
        Box::pin(async {
            Err(HttpClientError::UnsupportedScheme {
                scheme: "unix".to_owned(),
            })
        })
    })
}

fn resolve_target(scheme: &http::uri::Scheme, authority: &http::uri::Authority) -> ResolvedTarget {
    if scheme.as_str() == "unix" {
        // Unix domain sockets carry the socket path hex-encoded in the authority.
        // Decode it for observability; if decoding fails the IO connector rejects
        // the request with `InvalidUnixSocketPath` / `NonUtf8UnixSocketPath` and
        // metrics fall back to a placeholder rather than leaking the hex string.
        #[cfg(unix)]
        let address = crate::protocol::unix::authority_to_str(authority)
            .unwrap_or_else(|_| String::from("<invalid socket path>"));
        #[cfg(not(unix))]
        let address = authority.as_str().to_owned();
        return ResolvedTarget {
            address,
            metric_port: None,
            span_port: None,
        };
    }
    let metric_port = crate::metrics::default_port(scheme, authority);
    let span_port =
        apollo_http_shared::port::suppress_default_port(authority.port_u16(), scheme.as_str())
            .map(i64::from);
    ResolvedTarget {
        address: authority.host().to_owned(),
        metric_port: Some(metric_port),
        span_port,
    }
}

/// Guards held until the response body is consumed, ensuring spans and metrics cover
/// the full response transfer per OTel HTTP semantic conventions.
struct ClientGuards {
    _span_cx: OtelContext,
    _req_metrics: RequestMetrics,
}

/// The inner service that handles connection pool dispatch, metrics, and span attribute recording.
#[derive(Clone)]
struct HttpClientDispatch {
    state: Arc<Mutex<HttpClientState>>,
    metrics: HttpMetrics,
    spans: HttpSpans,
    configured_protocol_version: http::Version,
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
            let target = resolve_target(&scheme, &authority);
            let per_host = state
                .lock()
                .unwrap()
                .get_or_create((scheme.clone(), authority.clone()));
            let method = req.method().clone();

            let (mut req_metrics, req_body_size) = metrics.begin_request(
                &method,
                &scheme,
                &target.address,
                target.metric_port,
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

            match per_host(req, protocol_version.clone()).await {
                Ok(resp) => {
                    let status = resp.status();
                    req_metrics.on_success(status);
                    req_body_size.set(KeyValue::new(
                        semconv::HTTP_RESPONSE_STATUS_CODE,
                        i64::from(status.as_u16()),
                    ));
                    spans.on_response(
                        protocol_version.get(),
                        &target.address,
                        target.span_port,
                        status,
                        resp.headers(),
                    );

                    let resp_body_size = metrics.begin_response(
                        &method,
                        &scheme,
                        &target.address,
                        target.metric_port,
                        status,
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
                    spans.on_error(&target.address, target.span_port, &e.to_string());
                    Err(e)
                }
            }
        })
    }
}

/// A Tower [`Service`] that sends HTTP requests to upstream services.
///
/// The protocol is selected via [`HttpClientConfig`].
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
/// let client = HttpClient::new(&config).expect("valid config");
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
    inner: BoxCloneSyncService<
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
    /// Returns [`HttpClientError::Build`] if the TLS connector cannot be constructed.
    pub fn new(config: &HttpClientConfig) -> Result<Self, HttpClientError> {
        Self::with_clock(config, Clock::new())
    }

    /// Creates a new [`HttpClient`] with a custom clock. For testing only.
    #[doc(hidden)]
    pub fn with_clock(config: &HttpClientConfig, clock: Clock) -> Result<Self, HttpClientError> {
        // Re-run validation defensively so callers that bypass
        // `apollo_configuration::parse_yaml` still get the same parse-time
        // guarantees (well-formed proxy URL, supported scheme, …) the rest of
        // this function relies on. `parse_yaml` already calls this; the cost is
        // negligible and the result is a single source of truth for what a
        // valid `HttpClientConfig` looks like.
        apollo_configuration::validate(config.clone())
            .map_err(|source| HttpClientError::InvalidConfig { source })?;

        let mut http = HttpConnector::new();
        http.enforce_http(false);
        http.set_nodelay(config.tcp.nodelay);
        http.set_keepalive(Some(*config.tcp.keepalive));

        let tls_config = crate::tls::build_tls_config(config.protocol, &config.tls)?;

        let connect_timeout = *config.connect_timeout;

        let configured_protocol_version = match config.protocol {
            Protocol::Http2 => http::Version::HTTP_2,
            Protocol::Http1 | Protocol::Alpn => http::Version::HTTP_11,
        };
        let metrics = HttpMetrics::new(
            clock,
            config.telemetry.metrics.request_body_size,
            config.telemetry.metrics.response_body_size,
            config.telemetry.metrics.url_scheme,
        );
        let conn_metrics = metrics.connection_metrics();
        let h1_max_idle = config.http1.pool_max_idle_per_host.get();
        let h1_idle_timeout = *config.http1.pool_idle_timeout;
        let h2_idle_timeout = *config.http2.connection_idle_timeout;

        #[cfg(unix)]
        let unix_config = Arc::new(crate::protocol::unix::UnixSenderConfig {
            protocol: config.protocol,
            connect_timeout,
            h1_max_idle,
            h1_idle_timeout,
            h2_idle_timeout,
            keep_alive_interval: *config.http2.keep_alive_interval,
            keep_alive_timeout: *config.http2.keep_alive_timeout,
            keep_alive_while_idle: config.http2.keep_alive_while_idle,
            conn_metrics: conn_metrics.clone(),
        });

        let tcp_make_sender: Box<dyn Fn(PoolKey) -> HostSender + Send + Sync> =
            if let Some(proxy) = &config.proxy {
                let proxy_url = proxy.url.unredact();
                let proxy_host = proxy_url
                    .host_str()
                    .expect("validate above rejects URLs with no host")
                    .to_string();
                let proxy_port = proxy_url.port_or_known_default().expect(
                    "validate above rejects non-http(s) schemes, both of which have default ports",
                );
                // Tag connection metrics with the proxy as `network.peer.*` so
                // operators can tell from telemetry that traffic was proxied.
                let conn_metrics = conn_metrics.with_peer(proxy_host.as_str(), proxy_port);
                let proxy_config = Arc::new(crate::proxy::ProxySenderConfig {
                    proxy_host,
                    proxy_port,
                    proxy_auth: crate::proxy::proxy_authorization(proxy_url),
                    tls_config,
                    protocol: config.protocol,
                    connect_timeout,
                    h1_max_idle,
                    h1_idle_timeout,
                    h2_idle_timeout,
                    keep_alive_interval: *config.http2.keep_alive_interval,
                    keep_alive_timeout: *config.http2.keep_alive_timeout,
                    keep_alive_while_idle: config.http2.keep_alive_while_idle,
                    conn_metrics,
                });
                Box::new(move |key| crate::proxy::new_sender(&proxy_config, key))
            } else {
                let https = build_https_connector(http, tls_config, config.protocol);
                let h1_connector =
                    H1Connector::new(https.clone(), conn_metrics.clone(), connect_timeout);
                let h2_connector = H2Connector::new(
                    https.clone(),
                    conn_metrics.clone(),
                    connect_timeout,
                    *config.http2.keep_alive_interval,
                    *config.http2.keep_alive_timeout,
                    config.http2.keep_alive_while_idle,
                );
                match config.protocol {
                    Protocol::Http2 => Box::new(move |key| {
                        crate::protocol::h2::new_sender(
                            h2_connector.clone(),
                            h2_idle_timeout,
                            key,
                            |_| {},
                        )
                    }),
                    Protocol::Http1 => Box::new(move |key| {
                        crate::protocol::h1::new_sender(
                            h1_connector.clone(),
                            h1_max_idle,
                            h1_idle_timeout,
                            key,
                            |_req| {},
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
                }
            };

        // Branch on the URI scheme: `unix://` keys route through the Unix socket
        // connector; everything else goes through the TCP/TLS path built above.
        // Unix sockets are a separate transport — proxy configuration does not
        // apply to them.
        let make_sender: Box<dyn Fn(PoolKey) -> HostSender + Send + Sync> = {
            #[cfg(unix)]
            {
                Box::new(move |key| {
                    if key.0.as_str() == "unix" {
                        crate::protocol::unix::new_sender(&unix_config, key)
                    } else {
                        tcp_make_sender(key)
                    }
                })
            }
            #[cfg(not(unix))]
            {
                Box::new(move |key| {
                    if key.0.as_str() == "unix" {
                        unsupported_scheme_sender()
                    } else {
                        tcp_make_sender(key)
                    }
                })
            }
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
                spans,
            )
            .http_client_propagation()
            .service(dispatch);
        let inner = BoxCloneSyncService::new(service);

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
    /// The request URI must be absolute — it must include both a scheme and a host.
    /// `http://`, `https://`, and (on Unix targets) `unix://` are dispatched to the
    /// appropriate transport. Path-only URIs (e.g. `"/v1/data"`) return
    /// [`HttpClientError::Request`](crate::HttpClientError::Request).
    ///
    /// On non-Unix targets, a `unix://` request returns
    /// [`HttpClientError::UnsupportedScheme`](crate::HttpClientError::UnsupportedScheme).
    fn call(&mut self, req: http::Request<HttpBody>) -> Self::Future {
        self.inner.call(req)
    }
}

/// Compile-time assertion that [`HttpClient`] is `Send + Sync` so consumers can
/// hold it inside `Arc<_>` or hand it to APIs that require both auto-traits
/// (e.g. AWS Smithy's `HttpConnector`).
const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<HttpClient>();
};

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
    fn extract_pool_key_relative_uri_returns_invalid_uri_error() {
        let uri: http::Uri = "/path/only".parse().unwrap();
        let err = extract_pool_key(&uri).unwrap_err();
        assert!(matches!(err, HttpClientError::InvalidUri { .. }));
    }

    #[test]
    fn new_with_default_config_succeeds() {
        let config = HttpClientConfig::default();
        assert!(HttpClient::new(&config).is_ok());
    }

    #[test]
    fn new_returns_invalid_config_when_proxy_url_skips_validation() {
        // Construct a `HttpClientConfig` without going through `parse_yaml`, so
        // validation is bypassed. The proxy URL parses (every absolute URL does)
        // but has no host — exactly the case the validator catches.
        use crate::config::{ProxyConfig, ProxyUrl};
        let url: apollo_configuration::types::Url =
            "file:///not-a-network-url".parse().expect("parse");
        let config = HttpClientConfig {
            proxy: Some(ProxyConfig {
                url: ProxyUrl::new(url),
            }),
            ..HttpClientConfig::default()
        };

        let err = HttpClient::new(&config)
            .err()
            .expect("hostless proxy URL must be rejected");
        assert!(
            matches!(err, HttpClientError::InvalidConfig { .. }),
            "expected InvalidConfig, got {err:?}"
        );
    }

    #[tokio::test]
    async fn records_error_metric_on_failed_request() {
        let ctx = TelemetryContext::new();

        let config: HttpClientConfig =
            apollo_configuration::parse_yaml("connect_timeout: 1s", &Default::default())
                .expect("valid config");

        let (clock, _mock) = Clock::mock();
        let client = HttpClient::with_clock(&config, clock).expect("valid config");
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
