use apollo_configuration::configuration;
use apollo_http_shared::body::metrics::BodySizeGuard;
use apollo_http_shared::protocol::version_str;
use apollo_opentelemetry::metrics::HistogramExt;
use opentelemetry::KeyValue;
use opentelemetry::metrics::{Histogram, UpDownCounter};
use opentelemetry_semantic_conventions::{attribute as semconv, metric as metric_semconv};

use crate::spans::RequestInfo;

/// Opt-in metrics for HTTP server requests.
#[non_exhaustive]
#[configuration]
pub(crate) struct MetricsConfig {
    /// Record the `http.server.request.body.size` histogram.
    pub(crate) request_body_size: bool,
    /// Record the `http.server.response.body.size` histogram.
    pub(crate) response_body_size: bool,
}

pub(crate) struct HttpServerMetrics {
    pub(crate) request_duration: Histogram<f64>,
    pub(crate) active_requests: UpDownCounter<i64>,
    request_body_size: Histogram<f64>,
    response_body_size: Histogram<f64>,
}

impl HttpServerMetrics {
    pub(crate) fn new(meter: opentelemetry::metrics::Meter) -> Self {
        Self {
            request_duration: meter
                .f64_histogram(metric_semconv::HTTP_SERVER_REQUEST_DURATION)
                .with_description("Duration of HTTP server requests.")
                .with_unit("s")
                .build(),
            active_requests: meter
                .i64_up_down_counter(metric_semconv::HTTP_SERVER_ACTIVE_REQUESTS)
                .with_description("Number of active HTTP server requests.")
                .build(),
            request_body_size: meter
                .f64_histogram(metric_semconv::HTTP_SERVER_REQUEST_BODY_SIZE)
                .with_description("Size of HTTP server request bodies.")
                .with_unit("By")
                .build(),
            response_body_size: meter
                .f64_histogram(metric_semconv::HTTP_SERVER_RESPONSE_BODY_SIZE)
                .with_description("Size of HTTP server response bodies.")
                .with_unit("By")
                .build(),
        }
    }

    /// Returns a [`BodySizeGuard`] for counting request body bytes.
    ///
    /// Pass the guard to [`CountingBody`](apollo_http_shared::body::CountingBody) wrapping the
    /// incoming request body. The metric records when the body is dropped.
    /// Returns a no-op guard if `config.request_body_size` is disabled.
    pub(crate) fn request_body_guard(
        &self,
        config: &MetricsConfig,
        attrs: &[KeyValue],
    ) -> BodySizeGuard {
        if config.request_body_size {
            BodySizeGuard::new(self.request_body_size.record_on_drop(0.0, attrs))
        } else {
            BodySizeGuard::noop()
        }
    }

    /// Returns a [`BodySizeGuard`] for counting response body bytes.
    ///
    /// Pass the guard to [`CountingBody`](apollo_http_shared::body::CountingBody) wrapping the
    /// outgoing response body. The metric records when the body is dropped.
    /// Returns a no-op guard if `config.response_body_size` is disabled.
    pub(crate) fn response_body_guard(
        &self,
        config: &MetricsConfig,
        base_attrs: &[KeyValue],
        status_code: i64,
    ) -> BodySizeGuard {
        if config.response_body_size {
            let mut attrs = base_attrs.to_vec();
            attrs.push(KeyValue::new(
                semconv::HTTP_RESPONSE_STATUS_CODE,
                status_code,
            ));
            BodySizeGuard::new(self.response_body_size.record_on_drop(0.0, attrs))
        } else {
            BodySizeGuard::noop()
        }
    }
}

/// Builds the base metric attribute set shared by all HTTP server metrics.
pub(crate) fn base_attrs(info: &RequestInfo) -> Vec<KeyValue> {
    let mut attrs: Vec<KeyValue> = Vec::with_capacity(6);
    attrs.push(KeyValue::new(
        semconv::HTTP_REQUEST_METHOD,
        info.method.to_owned(),
    ));
    attrs.push(KeyValue::new(semconv::URL_SCHEME, info.scheme.to_owned()));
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
    attrs
}
