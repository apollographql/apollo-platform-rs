use apollo_configuration::configuration;
use apollo_configuration::types::HeaderName;
use apollo_http_shared::header::header_attr;
use apollo_http_shared::protocol::version_str;
use apollo_opentelemetry::metrics::RecordDurationGuard;
use http::{Request, Response};
use opentelemetry::trace::{SpanBuilder, SpanKind, Status, TraceContextExt};
use opentelemetry::{Context as OtelContext, KeyValue};
use opentelemetry_semantic_conventions::attribute as semconv;

/// Opt-in span attributes for HTTP server requests.
#[non_exhaustive]
#[configuration]
pub(crate) struct SpanConfig {
    /// Record `http.request.body.size` on spans. Only set when the request body is actually
    /// read; omitted if the body is not consumed.
    pub(crate) request_body_size: bool,
    /// Record `http.response.body.size` on spans.
    pub(crate) response_body_size: bool,
    /// Record `url.query` on spans. Disabled by default because query strings may contain
    /// sensitive data.
    pub(crate) url_query: bool,
    /// Record `client.port` on spans.
    pub(crate) client_port: bool,
    /// Record `network.transport` on spans. Always `tcp` for HTTP/1.1 and HTTP/2.
    pub(crate) network_transport: bool,
    /// Record `network.local.address` on spans. Set to the address the server is bound to
    /// (e.g. `"0.0.0.0"` or `"192.168.1.10"`).
    pub(crate) network_local_address: Option<String>,
    /// Record `network.local.port` on spans. Set to the port the server is listening on.
    pub(crate) network_local_port: Option<u16>,
    /// Record `network.peer.address` on spans.
    pub(crate) network_peer_address: bool,
    /// Record `network.peer.port` on spans.
    pub(crate) network_peer_port: bool,
    /// Request headers to record as `http.request.header.<name>` span attributes.
    pub(crate) request_headers: Vec<HeaderName>,
    /// Response headers to record as `http.response.header.<name>` span attributes.
    pub(crate) response_headers: Vec<HeaderName>,
}

/// Request extension that provides the HTTP route template for telemetry.
///
/// Insert this into request extensions to populate `http.route` on spans and metrics,
/// and to include the route in the span name as `{METHOD} {route}`.
///
/// Without this extension, the span name is just `{METHOD}`.
///
/// # Example
///
/// ```
/// use apollo_http_server_telemetry::HttpRoute;
/// use http::Request;
///
/// let mut request = Request::new(());
/// request.extensions_mut().insert(HttpRoute("/users/{id}".into()));
/// ```
#[derive(Debug, Clone)]
pub struct HttpRoute(pub String);

/// Request extension providing client and peer connection addresses for telemetry.
///
/// Insert this into request extensions to populate `client.address`, `client.port`,
/// `network.peer.address`, and `network.peer.port` on spans (subject to opt-in config via [`HttpServerTelemetryConfig`](crate::HttpServerTelemetryConfig)).
///
/// - `peer_*` fields represent the actual TCP connection peer.
/// - `client_*` fields represent the logical originating client, which may differ
///   behind a reverse proxy (e.g. derived from `X-Forwarded-For` / `Forwarded`).
///
/// # Example — raw hyper / Tower
///
/// ```no_run
/// use std::net::SocketAddr;
/// use apollo_http_server_telemetry::HttpConnectionInfo;
/// use http::Request;
///
/// fn add_connection_info(peer: SocketAddr, req: &mut Request<()>) {
///     req.extensions_mut().insert(HttpConnectionInfo {
///         peer_address: Some(peer.ip()),
///         peer_port: Some(peer.port()),
///         client_address: Some(peer.ip()), // same for direct connections
///         client_port: Some(peer.port()),
///     });
/// }
/// ```
#[derive(Debug, Clone, Default)]
pub struct HttpConnectionInfo {
    /// Logical client IP (`client.address`). Differs from `peer_address` behind a proxy.
    pub client_address: Option<std::net::IpAddr>,
    /// Logical client port (`client.port`).
    pub client_port: Option<u16>,
    /// TCP peer IP (`network.peer.address`).
    pub peer_address: Option<std::net::IpAddr>,
    /// TCP peer port (`network.peer.port`).
    pub peer_port: Option<u16>,
}

/// Pre-extracted HTTP request fields used for span and metric attribute building.
#[derive(Clone)]
pub(crate) struct RequestInfo {
    pub(crate) method: &'static str,
    pub(crate) scheme: &'static str,
    pub(crate) host: Option<String>,
    pub(crate) port: Option<u16>,
    pub(crate) route: Option<String>,
    pub(crate) protocol_version: http::Version,
}

/// Builds a [`SpanBuilder`] from an incoming HTTP request.
pub(crate) fn build_request_span<B>(
    req: &Request<B>,
    config: &SpanConfig,
    info: &RequestInfo,
) -> SpanBuilder {
    // Per OTel semconv: non-standard methods use "HTTP" as the span name verb.
    let span_name_method = if info.method == "_OTHER" {
        "HTTP"
    } else {
        info.method
    };
    let span_name: String = match &info.route {
        Some(r) => format!("{span_name_method} {r}"),
        None => span_name_method.to_owned(),
    };
    let original_method = (info.method == "_OTHER").then(|| req.method().as_str().to_owned());

    let user_agent = req
        .headers()
        .get(http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let conn = req.extensions().get::<HttpConnectionInfo>();

    let mut attrs: Vec<KeyValue> = Vec::with_capacity(14);
    attrs.push(KeyValue::new(
        semconv::HTTP_REQUEST_METHOD,
        info.method.to_owned(),
    ));
    if let Some(orig) = original_method {
        attrs.push(KeyValue::new(semconv::HTTP_REQUEST_METHOD_ORIGINAL, orig));
    }
    attrs.push(KeyValue::new(semconv::URL_SCHEME, info.scheme.to_owned()));
    attrs.push(KeyValue::new(
        semconv::URL_PATH,
        req.uri().path().to_owned(),
    ));
    if let Some(h) = &info.host {
        attrs.push(KeyValue::new(semconv::SERVER_ADDRESS, h.clone()));
    }
    if let Some(p) = info.port {
        attrs.push(KeyValue::new(semconv::SERVER_PORT, p as i64));
    }
    if let Some(r) = &info.route {
        attrs.push(KeyValue::new(semconv::HTTP_ROUTE, r.clone()));
    }
    attrs.push(KeyValue::new(
        semconv::NETWORK_PROTOCOL_VERSION,
        version_str(info.protocol_version),
    ));
    if let Some(ua) = user_agent {
        attrs.push(KeyValue::new(semconv::USER_AGENT_ORIGINAL, ua));
    }
    if config.url_query
        && let Some(q) = req.uri().query()
    {
        attrs.push(KeyValue::new(semconv::URL_QUERY, q.to_owned()));
    }
    if let Some(conn) = conn {
        if let Some(addr) = conn.client_address {
            attrs.push(KeyValue::new(semconv::CLIENT_ADDRESS, addr.to_string()));
        }
        if config.client_port
            && let Some(port) = conn.client_port
        {
            attrs.push(KeyValue::new(semconv::CLIENT_PORT, port as i64));
        }
        if config.network_peer_address
            && let Some(addr) = conn.peer_address
        {
            attrs.push(KeyValue::new(
                semconv::NETWORK_PEER_ADDRESS,
                addr.to_string(),
            ));
        }
        if config.network_peer_port
            && let Some(port) = conn.peer_port
        {
            attrs.push(KeyValue::new(semconv::NETWORK_PEER_PORT, port as i64));
        }
    }
    if config.network_transport {
        attrs.push(KeyValue::new(semconv::NETWORK_TRANSPORT, "tcp"));
    }
    if let Some(addr) = &config.network_local_address {
        attrs.push(KeyValue::new(semconv::NETWORK_LOCAL_ADDRESS, addr.clone()));
    }
    if let Some(port) = config.network_local_port {
        attrs.push(KeyValue::new(semconv::NETWORK_LOCAL_PORT, port as i64));
    }
    for name in &config.request_headers {
        if let Some(kv) = header_attr("http.request.header", req.headers(), name.as_str()) {
            attrs.push(kv);
        }
    }

    SpanBuilder::from_name(span_name)
        .with_kind(SpanKind::Server)
        .with_attributes(attrs)
}

/// Records response span attributes on the current span.
///
/// The caller must ensure the span is attached as the current context.
pub(crate) fn record_response<ResBody>(
    response: &Response<ResBody>,
    config: &SpanConfig,
    status: http::StatusCode,
    duration: &mut RecordDurationGuard,
) {
    let status_code = status.as_u16() as i64;
    let span_cx = OtelContext::current();
    let span = span_cx.span();

    span.set_attribute(KeyValue::new(
        semconv::HTTP_RESPONSE_STATUS_CODE,
        status_code,
    ));
    duration.set(KeyValue::new(
        semconv::HTTP_RESPONSE_STATUS_CODE,
        status_code,
    ));

    if status.is_client_error() || status.is_server_error() {
        let error_type = status_code.to_string();
        span.set_attribute(KeyValue::new(semconv::ERROR_TYPE, error_type.clone()));
        duration.set(KeyValue::new(semconv::ERROR_TYPE, error_type));
    }

    // Per OTel semconv for server spans: 5xx → Error; 4xx leaves status Unset.
    // Description is omitted because the reason is inferable from http.response.status_code.
    // https://opentelemetry.io/docs/specs/semconv/http/http-spans/#status
    if status.is_server_error() {
        span.set_status(Status::error(""));
    }

    for name in &config.response_headers {
        if let Some(kv) = header_attr("http.response.header", response.headers(), name.as_str()) {
            span.set_attribute(kv);
        }
    }
}

/// Records transport error span attributes on the current span.
///
/// The caller must ensure the span is attached as the current context.
pub(crate) fn record_error(error: &dyn std::fmt::Display, duration: &mut RecordDurationGuard) {
    let span_cx = OtelContext::current();
    let span = span_cx.span();
    span.set_attribute(KeyValue::new(semconv::ERROR_TYPE, "_OTHER"));
    span.set_status(Status::error(error.to_string()));
    duration.set(KeyValue::new(semconv::ERROR_TYPE, "_OTHER"));
}
