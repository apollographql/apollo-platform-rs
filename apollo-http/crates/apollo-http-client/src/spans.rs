use apollo_http_shared::header::header_attr;
use opentelemetry::KeyValue;
use opentelemetry::trace::{SpanBuilder, SpanKind, Status, TraceContextExt};

use crate::protocol::normalize_method;

use crate::config::SpansConfig;
use crate::protocol::HttpBody;

/// Manages OTel span creation and attribute recording for HTTP client requests.
#[derive(Clone)]
pub(crate) struct HttpSpans {
    spans_config: SpansConfig,
}

impl HttpSpans {
    pub(crate) fn new(spans_config: SpansConfig) -> Self {
        Self { spans_config }
    }

    /// Returns a closure for [`ServiceBuilderExt::traced`] that builds a client
    /// [`SpanBuilder`] from an outgoing HTTP request.
    pub(crate) fn make_span_fn(
        &self,
    ) -> impl Fn(&http::Request<HttpBody>) -> SpanBuilder + Clone + Send + 'static {
        let config = self.spans_config.clone();
        move |req: &http::Request<HttpBody>| {
            let method = normalize_method(req.method());
            let mut attrs = vec![
                KeyValue::new("http.request.method", method),
                KeyValue::new("url.full", req.uri().to_string()),
            ];
            if method == "_OTHER" {
                attrs.push(KeyValue::new(
                    "http.request.method_original",
                    req.method().as_str().to_owned(),
                ));
            }
            // https://opentelemetry.io/docs/specs/semconv/http/http-spans/
            if config.url_scheme {
                attrs.push(KeyValue::new(
                    "url.scheme",
                    req.uri().scheme_str().unwrap_or("").to_owned(),
                ));
            }
            if config.user_agent
                && let Some(ua) = req
                    .headers()
                    .get(http::header::USER_AGENT)
                    .and_then(|v| v.to_str().ok())
            {
                attrs.push(KeyValue::new("user_agent.original", ua.to_owned()));
            }
            if config.network_transport {
                attrs.push(KeyValue::new("network.transport", "tcp"));
            }
            if let Some(addr) = &config.network_local_address {
                attrs.push(KeyValue::new("network.local.address", addr.clone()));
            }
            if let Some(port) = config.network_local_port {
                attrs.push(KeyValue::new("network.local.port", port as i64));
            }
            for name in &config.request_headers {
                if let Some(kv) = header_attr("http.request.header", req.headers(), name.as_str()) {
                    attrs.push(kv);
                }
            }
            let span_name = if method == "_OTHER" { "HTTP" } else { method };
            SpanBuilder::from_name(span_name.to_owned())
                .with_kind(SpanKind::Client)
                .with_attributes(attrs)
        }
    }

    pub(crate) fn request_body_size(&self) -> bool {
        self.spans_config.request_body_size
    }

    pub(crate) fn response_body_size(&self) -> bool {
        self.spans_config.response_body_size
    }

    /// Sets response attributes on the current span after a successful HTTP exchange.
    pub(crate) fn on_response(
        &self,
        status: http::StatusCode,
        server_address: &str,
        server_port: Option<i64>,
        protocol_version: &str,
        resp_headers: &http::HeaderMap,
    ) {
        let status_code = status.as_u16() as i64;
        let cx = opentelemetry::Context::current();
        cx.span()
            .set_attribute(KeyValue::new("server.address", server_address.to_owned()));
        if let Some(port) = server_port {
            cx.span().set_attribute(KeyValue::new("server.port", port));
        }
        cx.span()
            .set_attribute(KeyValue::new("http.response.status_code", status_code));
        cx.span().set_attribute(KeyValue::new(
            "network.protocol.version",
            protocol_version.to_owned(),
        ));
        for name in &self.spans_config.response_headers {
            if let Some(kv) = header_attr("http.response.header", resp_headers, name.as_str()) {
                cx.span().set_attribute(kv);
            }
        }
        // Per OTel semconv for client spans: 4xx and 5xx → Error; description omitted
        // because the reason is inferable from http.response.status_code.
        // https://opentelemetry.io/docs/specs/semconv/http/http-spans/#status
        if status.is_client_error() || status.is_server_error() {
            cx.span()
                .set_attribute(KeyValue::new("error.type", status_code.to_string()));
            cx.span().set_status(Status::error(""));
        }
    }

    /// Sets error attributes on the current span after a transport-level failure.
    pub(crate) fn on_error(&self, server_address: &str, server_port: Option<i64>, error: &str) {
        let cx = opentelemetry::Context::current();
        cx.span()
            .set_attribute(KeyValue::new("server.address", server_address.to_owned()));
        if let Some(port) = server_port {
            cx.span().set_attribute(KeyValue::new("server.port", port));
        }
        cx.span()
            .set_attribute(KeyValue::new("error.type", "_OTHER"));
        cx.span().set_status(Status::error(error.to_owned()));
    }
}
