use apollo_configuration::configuration;
use apollo_configuration::types::HeaderName;

use crate::metrics::MetricsConfig;
use crate::spans::SpanConfig;

/// Configuration for HTTP server telemetry.
///
/// Construct via [`HttpServerTelemetryConfig::builder()`] for programmatic use, or via
/// [`apollo_configuration::parse_yaml`] to load from YAML. All settings default to off;
/// telemetry works out of the box with no configuration needed.
///
/// # Example — programmatic
///
/// ```rust
/// use apollo_http_server::HttpServerTelemetryConfig;
///
/// let config = HttpServerTelemetryConfig::builder()
///     .spans_request_body_size(true)
///     .metrics_request_body_size(true)
///     .metrics_response_body_size(true)
///     .build();
/// ```
///
/// # Example — YAML
///
/// ```yaml
/// spans:
///   request_body_size: true
///   response_body_size: true
///   response_headers:
///     - x-request-id
/// metrics:
///   request_body_size: true
///   response_body_size: true
/// ```
#[non_exhaustive]
#[configuration]
pub struct HttpServerTelemetryConfig {
    /// Span-level configuration.
    pub(crate) spans: SpanConfig,
    /// Metrics-level configuration.
    pub(crate) metrics: MetricsConfig,
}

impl HttpServerTelemetryConfig {
    /// Returns a builder for constructing an [`HttpServerTelemetryConfig`].
    pub fn builder() -> HttpServerTelemetryConfigBuilder {
        HttpServerTelemetryConfigBuilder::default()
    }
}

/// Builder for [`HttpServerTelemetryConfig`].
///
/// Obtain via [`HttpServerTelemetryConfig::builder()`].
#[derive(Debug, Default)]
pub struct HttpServerTelemetryConfigBuilder {
    spans: SpanConfig,
    metrics: MetricsConfig,
}

impl HttpServerTelemetryConfigBuilder {
    /// Capture `http.request.body.size` as a span attribute.
    pub fn spans_request_body_size(mut self, value: bool) -> Self {
        self.spans.request_body_size = value;
        self
    }

    /// Capture `http.response.body.size` as a span attribute.
    pub fn spans_response_body_size(mut self, value: bool) -> Self {
        self.spans.response_body_size = value;
        self
    }

    /// Capture `url.query` as a span attribute.
    pub fn spans_url_query(mut self, value: bool) -> Self {
        self.spans.url_query = value;
        self
    }

    /// Capture `client.port` as a span attribute.
    pub fn spans_client_port(mut self, value: bool) -> Self {
        self.spans.client_port = value;
        self
    }

    /// Capture `network.transport` as a span attribute.
    pub fn spans_network_transport(mut self, value: bool) -> Self {
        self.spans.network_transport = value;
        self
    }

    /// Set `network.local.address` on every span (the address the server is bound to).
    pub fn spans_network_local_address(mut self, address: impl Into<String>) -> Self {
        self.spans.network_local_address = Some(address.into());
        self
    }

    /// Set `network.local.port` on every span (the port the server is listening on).
    pub fn spans_network_local_port(mut self, port: u16) -> Self {
        self.spans.network_local_port = Some(port);
        self
    }

    /// Capture `network.peer.address` (TCP peer IP) as a span attribute.
    pub fn spans_network_peer_address(mut self, value: bool) -> Self {
        self.spans.network_peer_address = value;
        self
    }

    /// Capture `network.peer.port` (TCP peer port) as a span attribute.
    pub fn spans_network_peer_port(mut self, value: bool) -> Self {
        self.spans.network_peer_port = value;
        self
    }

    /// Headers to capture as `http.request.header.<name>` span attributes.
    pub fn spans_request_headers(
        mut self,
        headers: impl IntoIterator<Item = impl Into<HeaderName>>,
    ) -> Self {
        self.spans.request_headers = headers.into_iter().map(Into::into).collect();
        self
    }

    /// Headers to capture as `http.response.header.<name>` span attributes.
    pub fn spans_response_headers(
        mut self,
        headers: impl IntoIterator<Item = impl Into<HeaderName>>,
    ) -> Self {
        self.spans.response_headers = headers.into_iter().map(Into::into).collect();
        self
    }

    /// Record the `http.server.request.body.size` histogram.
    pub fn metrics_request_body_size(mut self, value: bool) -> Self {
        self.metrics.request_body_size = value;
        self
    }

    /// Record the `http.server.response.body.size` histogram.
    pub fn metrics_response_body_size(mut self, value: bool) -> Self {
        self.metrics.response_body_size = value;
        self
    }

    /// Build the [`HttpServerTelemetryConfig`].
    pub fn build(self) -> HttpServerTelemetryConfig {
        HttpServerTelemetryConfig {
            spans: self.spans,
            metrics: self.metrics,
        }
    }
}
