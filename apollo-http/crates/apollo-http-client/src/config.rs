use apollo_configuration::Validate;
use apollo_configuration::configuration;
use apollo_configuration::types::{Duration, HeaderName};
use std::num::NonZeroUsize;
use std::time::Duration as StdDuration;

/// HTTP protocol version to use for connections.
#[non_exhaustive]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    /// HTTP/1.1 only (default).
    #[default]
    Http1,
    /// HTTP/2 only.
    ///
    /// Over HTTPS, ALPN is configured automatically — the server selects HTTP/2 during
    /// the TLS handshake if it supports it. Over plain HTTP, h2c (HTTP/2 cleartext) is
    /// used with prior knowledge: the client speaks HTTP/2 directly without an Upgrade
    /// round trip. Use this variant only when you know the server supports h2c.
    Http2,
    /// Negotiate HTTP/1.1 or HTTP/2 automatically.
    ///
    /// Over HTTPS, ALPN is used: the server selects a protocol during the TLS handshake
    /// at no extra cost. Over plain HTTP, ALPN is unavailable and the connection always
    /// falls back to HTTP/1.1 — use [`Http2`](Protocol::Http2) explicitly if the server
    /// supports h2c.
    Alpn,
}

impl Validate for Protocol {}

/// HTTP/2 connection settings.
///
/// These apply when `protocol` is `http2`, and to HTTP/2 connections
/// negotiated under `protocol: alpn`.
#[non_exhaustive]
#[configuration]
pub(crate) struct Http2Config {
    /// How long an idle HTTP/2 connection is kept before being closed. The
    /// connection is considered idle when no requests are in flight.
    #[config(default = Duration::from(StdDuration::from_secs(300)))]
    pub(crate) connection_idle_timeout: Duration,

    /// Interval at which HTTP/2 PING frames are sent to detect dead
    /// connections and prevent proxies from closing idle connections.
    #[config(default = Duration::from(StdDuration::from_secs(30)))]
    pub(crate) keep_alive_interval: Duration,

    /// How long to wait for a PING acknowledgement before closing the
    /// connection.
    #[config(default = Duration::from(StdDuration::from_secs(20)))]
    pub(crate) keep_alive_timeout: Duration,

    /// Whether to send keep-alive pings when there are no active streams.
    #[config(default = true)]
    pub(crate) keep_alive_while_idle: bool,
}

/// HTTP/1.1 connection pool settings.
///
/// These apply when `protocol` is `http1`, and to HTTP/1.1 connections
/// negotiated under `protocol: alpn`. They have no effect when `protocol`
/// is `http2` — HTTP/2 uses a single persistent connection per host.
#[non_exhaustive]
#[configuration]
pub(crate) struct Http1Config {
    /// Maximum idle connections kept open per host.
    #[config(default = NonZeroUsize::new(10).unwrap())]
    pub(crate) pool_max_idle_per_host: NonZeroUsize,

    /// How long idle connections are kept alive before being closed.
    #[config(default = Duration::from(StdDuration::from_secs(90)))]
    pub(crate) pool_idle_timeout: Duration,
}

/// Metrics opt-in settings.
///
/// Controls which optional OTel HTTP client metrics are recorded and which opt-in attributes
/// are included. All are disabled by default, as required by the
/// [HTTP semantic conventions](https://opentelemetry.io/docs/specs/semconv/http/http-metrics/).
#[non_exhaustive]
#[configuration]
pub(crate) struct MetricsConfig {
    /// Enable recording of `http.client.request.body.size`.
    ///
    /// Opt-In per the OTel HTTP semantic conventions.
    pub(crate) request_body_size: bool,

    /// Enable recording of `http.client.response.body.size`.
    ///
    /// Opt-In per the OTel HTTP semantic conventions.
    pub(crate) response_body_size: bool,

    /// Include the `url.scheme` attribute on all HTTP client metrics.
    ///
    /// Opt-In per the OTel HTTP semantic conventions.
    pub(crate) url_scheme: bool,
}

/// Spans opt-in settings.
#[non_exhaustive]
#[configuration]
pub(crate) struct SpansConfig {
    /// Capture `url.scheme` as a span attribute.
    ///
    /// Opt-In per the OTel HTTP semantic conventions.
    pub(crate) url_scheme: bool,

    /// Capture `http.request.body.size` as a span attribute (actual bytes sent).
    ///
    /// Opt-In per the OTel HTTP semantic conventions.
    pub(crate) request_body_size: bool,

    /// Capture `http.response.body.size` as a span attribute (actual bytes received).
    ///
    /// Opt-In per the OTel HTTP semantic conventions.
    pub(crate) response_body_size: bool,

    /// Capture `user_agent.original` from the outgoing `User-Agent` request header.
    ///
    /// Opt-In per the OTel HTTP semantic conventions.
    pub(crate) user_agent: bool,

    /// Capture `network.transport` as a span attribute. Always `"tcp"` for HTTP/1.1 and HTTP/2.
    ///
    /// Opt-In per the OTel HTTP semantic conventions.
    pub(crate) network_transport: bool,

    /// Record as `network.local.address`. Set to the outbound IP address of this service
    /// (e.g. `"192.168.1.10"`). Opt-In per the OTel HTTP semantic conventions. `None` by default.
    pub(crate) network_local_address: Option<String>,

    /// Record as `network.local.port`. Set to the source port this service binds to, if fixed.
    /// Opt-In per the OTel HTTP semantic conventions. `None` by default.
    pub(crate) network_local_port: Option<u16>,

    /// HTTP request header names to capture as span attributes (case-insensitive).
    ///
    /// Each header `x-foo` becomes `http.request.header.x-foo` with a string-array value.
    /// Opt-In per the OTel HTTP semantic conventions.
    #[config(skip_validate)]
    pub(crate) request_headers: Vec<HeaderName>,

    /// HTTP response header names to capture as span attributes (case-insensitive).
    ///
    /// Each header `x-foo` becomes `http.response.header.x-foo` with a string-array value.
    /// Opt-In per the OTel HTTP semantic conventions.
    #[config(skip_validate)]
    pub(crate) response_headers: Vec<HeaderName>,
}

/// Telemetry settings.
#[non_exhaustive]
#[configuration]
pub(crate) struct TelemetryConfig {
    /// Metrics opt-in settings.
    pub(crate) metrics: MetricsConfig,

    /// Spans opt-in settings.
    pub(crate) spans: SpansConfig,
}

/// Configuration for [`HttpClient`](crate::HttpClient).
///
/// Create via [`HttpClientConfig::builder()`] for programmatic construction, or
/// via [`apollo_configuration::parse_yaml`] to load from YAML. All settings have
/// sensible defaults; [`HttpClientConfig::default()`] produces a working HTTP/1.1 client.
///
/// # Span attributes
///
/// Follows the [OTel HTTP client span semantic conventions](https://opentelemetry.io/docs/specs/semconv/http/http-spans/).
///
/// **Always recorded:**
/// `http.request.method`, `url.full`, `server.address`, `server.port` (non-default only),
/// `http.response.status_code`, `network.protocol.version`, `error.type` (4xx/5xx/transport).
/// Non-standard methods use `_OTHER` and set `http.request.method_original`.
///
/// **Opt-in** (disabled by default, configure under `telemetry.spans`):
///
/// | Attribute | Setting |
/// |-----------|---------|
/// | `url.scheme` | `url_scheme` |
/// | `http.request.body.size` | `request_body_size` |
/// | `http.response.body.size` | `response_body_size` |
/// | `user_agent.original` | `user_agent` |
/// | `network.transport` | `network_transport` (always `"tcp"`) |
/// | `network.local.address` | `network_local_address` (static value, set at startup) |
/// | `network.local.port` | `network_local_port` (static value, set at startup) |
/// | `http.request.header.<name>` | `request_headers` |
/// | `http.response.header.<name>` | `response_headers` |
///
/// **Not supported:** `url.template`, `http.request.size`, `http.response.size`,
/// `network.peer.address`, `network.peer.port`, `user_agent.synthetic.type`.
///
/// # Example — programmatic
/// ```rust
/// use apollo_http_client::{HttpClientConfig, Protocol};
/// use std::time::Duration;
///
/// let config = HttpClientConfig::builder()
///     .protocol(Protocol::Alpn)
///     .connect_timeout(Duration::from_secs(5))
///     .build();
/// ```
///
/// # Example — YAML
/// ```yaml
/// protocol: alpn
/// connect_timeout: 5s
/// http1:
///   pool_max_idle_per_host: 20
/// http2:
///   connection_idle_timeout: 5m
/// telemetry:
///   metrics:
///     request_body_size: true
///     response_body_size: true
///     url_scheme: true
///   spans:
///     request_headers:
///       - x-request-id
///     response_headers:
///       - x-trace-id
/// ```
#[non_exhaustive]
#[configuration]
pub struct HttpClientConfig {
    /// Connection timeout covering both the TCP dial and TLS handshake.
    #[config(default = Duration::from(StdDuration::from_secs(10)))]
    pub(crate) connect_timeout: Duration,

    /// HTTP/1.1 connection pool settings.
    pub(crate) http1: Http1Config,

    /// HTTP/2 connection settings.
    pub(crate) http2: Http2Config,

    /// HTTP protocol version to use.
    pub(crate) protocol: Protocol,

    /// Telemetry opt-in settings.
    pub(crate) telemetry: TelemetryConfig,

    /// Skip TLS certificate verification. Only use in development or testing.
    pub(crate) danger_accept_invalid_certs: bool,
}

impl HttpClientConfig {
    /// Returns a builder for programmatic construction of [`HttpClientConfig`].
    ///
    /// All settings default to the same values as [`HttpClientConfig::default()`].
    pub fn builder() -> HttpClientConfigBuilder {
        HttpClientConfigBuilder(Default::default())
    }
}

/// Builder for [`HttpClientConfig`].
///
/// Obtain via [`HttpClientConfig::builder()`]. All settings are optional and
/// default to the same values as [`HttpClientConfig::default()`].
pub struct HttpClientConfigBuilder(pub(crate) HttpClientConfig);

impl HttpClientConfigBuilder {
    /// Sets the HTTP protocol version. Defaults to [`Protocol::Http1`].
    pub fn protocol(mut self, protocol: Protocol) -> Self {
        self.0.protocol = protocol;
        self
    }

    /// Sets the TCP + TLS connection timeout. Defaults to 10 seconds.
    pub fn connect_timeout(mut self, timeout: StdDuration) -> Self {
        self.0.connect_timeout = timeout.into();
        self
    }

    /// Sets the maximum number of idle HTTP/1.1 connections per host. Defaults to 10.
    pub fn http1_pool_max_idle_per_host(mut self, n: NonZeroUsize) -> Self {
        self.0.http1.pool_max_idle_per_host = n;
        self
    }

    /// Sets how long idle HTTP/1.1 connections are kept before being closed. Defaults to 90 seconds.
    pub fn http1_pool_idle_timeout(mut self, timeout: StdDuration) -> Self {
        self.0.http1.pool_idle_timeout = timeout.into();
        self
    }

    /// Sets how long an idle HTTP/2 connection is kept before being closed. Defaults to 5 minutes.
    pub fn http2_connection_idle_timeout(mut self, timeout: StdDuration) -> Self {
        self.0.http2.connection_idle_timeout = timeout.into();
        self
    }

    /// Sets the HTTP/2 keep-alive ping interval. Defaults to 30 seconds.
    pub fn http2_keep_alive_interval(mut self, interval: StdDuration) -> Self {
        self.0.http2.keep_alive_interval = interval.into();
        self
    }

    /// Sets how long to wait for a keep-alive ping acknowledgement. Defaults to 20 seconds.
    pub fn http2_keep_alive_timeout(mut self, timeout: StdDuration) -> Self {
        self.0.http2.keep_alive_timeout = timeout.into();
        self
    }

    /// Sets whether to send keep-alive pings when there are no active streams. Defaults to `true`.
    pub fn http2_keep_alive_while_idle(mut self, enabled: bool) -> Self {
        self.0.http2.keep_alive_while_idle = enabled;
        self
    }

    /// Disables TLS certificate verification. Only use in development or testing.
    pub fn danger_accept_invalid_certs(mut self, accept: bool) -> Self {
        self.0.danger_accept_invalid_certs = accept;
        self
    }

    /// Captures `url.scheme` as a span attribute. Disabled by default (Opt-In per OTel spec).
    pub fn spans_url_scheme(mut self, enabled: bool) -> Self {
        self.0.telemetry.spans.url_scheme = enabled;
        self
    }

    /// Captures `http.request.body.size` as a span attribute. Disabled by default (Opt-In per OTel spec).
    pub fn spans_request_body_size(mut self, enabled: bool) -> Self {
        self.0.telemetry.spans.request_body_size = enabled;
        self
    }

    /// Captures `http.response.body.size` as a span attribute. Disabled by default (Opt-In per OTel spec).
    pub fn spans_response_body_size(mut self, enabled: bool) -> Self {
        self.0.telemetry.spans.response_body_size = enabled;
        self
    }

    /// Captures `user_agent.original` from the outgoing `User-Agent` header. Disabled by default (Opt-In per OTel spec).
    pub fn spans_user_agent(mut self, enabled: bool) -> Self {
        self.0.telemetry.spans.user_agent = enabled;
        self
    }

    /// Captures `network.transport` as a span attribute. Disabled by default (Opt-In per OTel spec).
    pub fn spans_network_transport(mut self, enabled: bool) -> Self {
        self.0.telemetry.spans.network_transport = enabled;
        self
    }

    /// Sets `network.local.address` on every span (the outbound IP address of this service).
    pub fn spans_network_local_address(mut self, address: impl Into<String>) -> Self {
        self.0.telemetry.spans.network_local_address = Some(address.into());
        self
    }

    /// Sets `network.local.port` on every span (the source port this service binds to).
    pub fn spans_network_local_port(mut self, port: u16) -> Self {
        self.0.telemetry.spans.network_local_port = Some(port);
        self
    }

    /// Enables recording of `http.client.request.body.size`. Disabled by default (Opt-In per OTel spec).
    pub fn metrics_request_body_size(mut self, enabled: bool) -> Self {
        self.0.telemetry.metrics.request_body_size = enabled;
        self
    }

    /// Enables recording of `http.client.response.body.size`. Disabled by default (Opt-In per OTel spec).
    pub fn metrics_response_body_size(mut self, enabled: bool) -> Self {
        self.0.telemetry.metrics.response_body_size = enabled;
        self
    }

    /// Includes the `url.scheme` attribute on all metrics. Disabled by default (Opt-In per OTel spec).
    pub fn metrics_url_scheme(mut self, enabled: bool) -> Self {
        self.0.telemetry.metrics.url_scheme = enabled;
        self
    }

    /// Sets the request header names to capture as span attributes. Empty by default (Opt-In per OTel spec).
    pub fn spans_request_headers(
        mut self,
        headers: impl IntoIterator<Item = impl Into<HeaderName>>,
    ) -> Self {
        self.0.telemetry.spans.request_headers = headers.into_iter().map(Into::into).collect();
        self
    }

    /// Sets the response header names to capture as span attributes. Empty by default (Opt-In per OTel spec).
    pub fn spans_response_headers(
        mut self,
        headers: impl IntoIterator<Item = impl Into<HeaderName>>,
    ) -> Self {
        self.0.telemetry.spans.response_headers = headers.into_iter().map(Into::into).collect();
        self
    }

    /// Builds the [`HttpClientConfig`].
    pub fn build(self) -> HttpClientConfig {
        self.0
    }
}
