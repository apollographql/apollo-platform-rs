use std::sync::Arc;

use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::metrics::{
    Clock, HistogramExt, RecordDurationGuard, TrackGuard, UpDownCounterExt,
};
use http::uri::{Authority, Scheme};
use http::{Method, StatusCode};
use opentelemetry::KeyValue;
use opentelemetry::metrics::{Histogram, UpDownCounter};
use opentelemetry_semantic_conventions::{attribute as semconv, metric as metric_semconv};

use apollo_http_shared::body::BodySizeGuard;
use apollo_http_shared::method::normalize_method;

use crate::protocol::{ProtocolVersionCell, version_str};

/// Returns the effective port for a connection for use in the OTel `server.port` metric attribute,
/// defaulting to 443 for HTTPS and 80 for HTTP.
pub(crate) fn default_port(scheme: &http::uri::Scheme, authority: &http::uri::Authority) -> i64 {
    authority.port_u16().map(i64::from).unwrap_or_else(|| {
        if *scheme == http::uri::Scheme::HTTPS {
            443
        } else {
            80
        }
    })
}

// Suggested histogram boundaries from OTel HTTP semantic conventions.
const REQUEST_DURATION_BOUNDARIES: &[f64] = &[
    0.005, 0.01, 0.025, 0.05, 0.075, 0.1, 0.25, 0.5, 0.75, 1.0, 2.5, 5.0, 7.5, 10.0,
];
const CONNECTION_DURATION_BOUNDARIES: &[f64] = &[
    0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0, 120.0, 300.0,
];
const BODY_SIZE_BOUNDARIES: &[f64] = &[
    0.0,
    1_024.0,
    4_096.0,
    16_384.0,
    65_536.0,
    262_144.0,
    1_048_576.0,
    4_194_304.0,
    16_777_216.0,
];

/// OTel semconv standard value for `http.connection.state` attribute.
pub(crate) const STATE_IDLE: &str = "idle";
/// OTel semconv standard value for `http.connection.state` attribute.
pub(crate) const STATE_ACTIVE: &str = "active";
/// Custom value for `http.connection.state` attribute while a connection is being created.
pub(crate) const STATE_CUSTOM_CONNECTING: &str = "connecting";

#[derive(Clone, Debug)]
pub(crate) struct HttpMetrics {
    active_requests: UpDownCounter<i64>,
    request_duration: Histogram<f64>,
    request_body_size: Histogram<f64>,
    response_body_size: Histogram<f64>,
    connection_duration: Histogram<f64>,
    open_connections: UpDownCounter<i64>,
    clock: Clock,
    record_request_body_size: bool,
    record_response_body_size: bool,
    record_url_scheme: bool,
}

impl HttpMetrics {
    pub(crate) fn new(
        clock: Clock,
        record_request_body_size: bool,
        record_response_body_size: bool,
        record_url_scheme: bool,
    ) -> Self {
        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());

        let active_requests = meter
            .i64_up_down_counter(metric_semconv::HTTP_CLIENT_ACTIVE_REQUESTS)
            .with_description("Number of HTTP requests currently in flight")
            .with_unit("{request}")
            .build();

        let request_duration = meter
            .f64_histogram(metric_semconv::HTTP_CLIENT_REQUEST_DURATION)
            .with_description("Duration of HTTP client requests")
            .with_unit("s")
            .with_boundaries(REQUEST_DURATION_BOUNDARIES.to_vec())
            .build();

        let request_body_size = meter
            .f64_histogram(metric_semconv::HTTP_CLIENT_REQUEST_BODY_SIZE)
            .with_description("Size of HTTP request bodies sent by the client")
            .with_unit("By")
            .with_boundaries(BODY_SIZE_BOUNDARIES.to_vec())
            .build();

        let response_body_size = meter
            .f64_histogram(metric_semconv::HTTP_CLIENT_RESPONSE_BODY_SIZE)
            .with_description("Size of HTTP response bodies received by the client")
            .with_unit("By")
            .with_boundaries(BODY_SIZE_BOUNDARIES.to_vec())
            .build();

        let connection_duration = meter
            .f64_histogram(metric_semconv::HTTP_CLIENT_CONNECTION_DURATION)
            .with_description("Duration of outbound HTTP connections from establishment to close")
            .with_unit("s")
            .with_boundaries(CONNECTION_DURATION_BOUNDARIES.to_vec())
            .build();

        let open_connections = meter
            .i64_up_down_counter(metric_semconv::HTTP_CLIENT_OPEN_CONNECTIONS)
            .with_description("Number of open connections in the HTTP client pool")
            .with_unit("{connection}")
            .build();

        Self {
            active_requests,
            request_duration,
            request_body_size,
            response_body_size,
            connection_duration,
            open_connections,
            clock,
            record_request_body_size,
            record_response_body_size,
            record_url_scheme,
        }
    }

    /// Starts tracking a single in-flight request.
    ///
    /// `server_port` is recorded as the `server.port` attribute when `Some`; for transports
    /// without a port (e.g. Unix domain sockets) pass `None` and the attribute is omitted.
    ///
    /// Returns OTel metric guards for the request. Call [`RequestMetrics::on_success`] or
    /// [`RequestMetrics::on_error`] to record the outcome before dropping.
    pub(crate) fn begin_request(
        &self,
        method: &Method,
        scheme: &Scheme,
        server_address: &str,
        server_port: Option<i64>,
        version: ProtocolVersionCell,
    ) -> (RequestMetrics, BodySizeGuard) {
        let method = normalize_method(method);

        // `base` is the common starting attribute set for both the duration timer and the
        // request body size guard. `active_requests` uses a separate set without `network.protocol.version` —
        // the OTel HTTP client spec does not include it on that instrument.
        let mut base = vec![
            KeyValue::new(semconv::HTTP_REQUEST_METHOD, method),
            KeyValue::new(
                semconv::NETWORK_PROTOCOL_VERSION,
                version_str(version.get()),
            ),
            KeyValue::new(semconv::SERVER_ADDRESS, server_address.to_owned()),
        ];
        let mut active_attrs = vec![
            KeyValue::new(semconv::HTTP_REQUEST_METHOD, method),
            KeyValue::new(semconv::SERVER_ADDRESS, server_address.to_owned()),
        ];
        if let Some(port) = server_port {
            base.push(KeyValue::new(semconv::SERVER_PORT, port));
            active_attrs.push(KeyValue::new(semconv::SERVER_PORT, port));
        }
        if self.record_url_scheme {
            base.push(KeyValue::new(semconv::URL_SCHEME, scheme.to_string()));
            active_attrs.push(KeyValue::new(semconv::URL_SCHEME, scheme.to_string()));
        }
        let req_metrics = RequestMetrics {
            _active: self.active_requests.track(active_attrs),
            timer: self
                .request_duration
                .record_duration_on_drop_with_clock(self.clock.clone(), base.clone()),
            version,
        };
        let body_size = if self.record_request_body_size {
            BodySizeGuard::new(self.request_body_size.record_on_drop(0.0, base))
        } else {
            BodySizeGuard::noop()
        };
        (req_metrics, body_size)
    }

    /// Returns a guard that records `http.client.response.body.size` when the response body is dropped.
    ///
    /// `server_port` is recorded as the `server.port` attribute when `Some`; pass `None`
    /// for transports without a port.
    pub(crate) fn begin_response(
        &self,
        method: &Method,
        scheme: &Scheme,
        server_address: &str,
        server_port: Option<i64>,
        status_code: StatusCode,
    ) -> BodySizeGuard {
        let method = normalize_method(method);

        if self.record_response_body_size {
            let mut attrs = vec![
                KeyValue::new(semconv::HTTP_REQUEST_METHOD, method),
                KeyValue::new(
                    semconv::HTTP_RESPONSE_STATUS_CODE,
                    i64::from(status_code.as_u16()),
                ),
                KeyValue::new(semconv::SERVER_ADDRESS, server_address.to_owned()),
            ];
            if let Some(port) = server_port {
                attrs.push(KeyValue::new(semconv::SERVER_PORT, port));
            }
            if self.record_url_scheme {
                attrs.push(KeyValue::new(semconv::URL_SCHEME, scheme.to_string()));
            }
            BodySizeGuard::new(self.response_body_size.record_on_drop(0.0, attrs))
        } else {
            BodySizeGuard::noop()
        }
    }

    /// Returns a [`ConnectionMetrics`] handle for use by connector types when establishing connections.
    pub(crate) fn connection_metrics(&self) -> ConnectionMetrics {
        ConnectionMetrics {
            counter: self.open_connections.clone(),
            duration: self.connection_duration.clone(),
            record_url_scheme: self.record_url_scheme,
            peer: None,
        }
    }
}

/// TCP peer for a connection — set when the peer differs from the logical
/// `server.*` target, i.e. when a proxy is in the path.
#[derive(Clone)]
struct Peer {
    address: Arc<str>,
    port: u16,
}

/// Metrics handles for tracking connection lifecycle.
#[derive(Clone)]
pub(crate) struct ConnectionMetrics {
    counter: UpDownCounter<i64>,
    duration: Histogram<f64>,
    record_url_scheme: bool,
    peer: Option<Peer>,
}

impl ConnectionMetrics {
    /// Returns a copy of this `ConnectionMetrics` tagged with `network.peer.*`
    /// attributes pointing at `host:port`. Use when the actual TCP peer differs
    /// from the logical `server.*` target — i.e. when a proxy is in the path.
    pub(crate) fn with_peer(mut self, host: impl Into<Arc<str>>, port: u16) -> Self {
        self.peer = Some(Peer {
            address: host.into(),
            port,
        });
        self
    }

    /// Builds the OTel attribute set for a connection.
    ///
    /// Pass `Some(state)` to include `http.connection.state`; pass `None` to omit it.
    pub(crate) fn connection_attrs(
        &self,
        protocol_version: Option<http::Version>,
        scheme: &Scheme,
        authority: &Authority,
        state: Option<&'static str>,
    ) -> Vec<KeyValue> {
        let server_address = authority.host();
        let server_port = default_port(scheme, authority);

        let mut attrs = vec![
            KeyValue::new(semconv::SERVER_ADDRESS, server_address.to_string()),
            KeyValue::new(semconv::SERVER_PORT, server_port),
        ];
        if let Some(protocol_version) = protocol_version {
            attrs.push(KeyValue::new(
                semconv::NETWORK_PROTOCOL_VERSION,
                version_str(protocol_version),
            ));
        }
        if self.record_url_scheme {
            attrs.push(KeyValue::new(semconv::URL_SCHEME, scheme.to_string()));
        }
        if let Some(s) = state {
            attrs.push(KeyValue::new(semconv::HTTP_CONNECTION_STATE, s));
        }
        if let Some(peer) = &self.peer {
            attrs.push(KeyValue::new(
                semconv::NETWORK_PEER_ADDRESS,
                peer.address.to_string(),
            ));
            attrs.push(KeyValue::new(
                semconv::NETWORK_PEER_PORT,
                i64::from(peer.port),
            ));
        }
        attrs
    }

    /// Builds the OTel attribute set for a Unix domain socket connection.
    ///
    /// Unlike [`Self::connection_attrs`], this omits `server.port` (sockets have no
    /// port). `server.address` carries the literal socket path. When `record_url_scheme`
    /// is enabled, `url.scheme = "unix"`.
    #[cfg(unix)]
    pub(crate) fn connection_attrs_unix(
        &self,
        server_address: &str,
        protocol_version: Option<http::Version>,
        state: Option<&'static str>,
    ) -> Vec<KeyValue> {
        let mut attrs = vec![KeyValue::new(
            semconv::SERVER_ADDRESS,
            server_address.to_owned(),
        )];
        if let Some(protocol_version) = protocol_version {
            attrs.push(KeyValue::new(
                semconv::NETWORK_PROTOCOL_VERSION,
                version_str(protocol_version),
            ));
        }
        if self.record_url_scheme {
            attrs.push(KeyValue::new(semconv::URL_SCHEME, "unix"));
        }
        if let Some(s) = state {
            attrs.push(KeyValue::new(semconv::HTTP_CONNECTION_STATE, s));
        }
        attrs
    }

    pub(crate) fn counter(&self) -> &UpDownCounter<i64> {
        &self.counter
    }

    pub(crate) fn duration_histogram(&self) -> &Histogram<f64> {
        &self.duration
    }
}

/// OTel metric guards for a single in-flight request.
///
/// Call [`on_success`](Self::on_success) or [`on_error`](Self::on_error) to record the
/// outcome. Metrics are finalized on drop, so they are always recorded even if the
/// request is cancelled.
pub(crate) struct RequestMetrics {
    _active: TrackGuard<i64>,
    timer: RecordDurationGuard,
    version: ProtocolVersionCell,
}

impl Drop for RequestMetrics {
    fn drop(&mut self) {
        self.timer.set(KeyValue::new(
            semconv::NETWORK_PROTOCOL_VERSION,
            version_str(self.version.get()),
        ));
    }
}

impl RequestMetrics {
    /// Sets the response status code. Also sets `error.type` for 4xx/5xx responses.
    pub(crate) fn on_success(&mut self, status: http::StatusCode) {
        let status_code = status.as_u16();
        self.timer.set(KeyValue::new(
            semconv::HTTP_RESPONSE_STATUS_CODE,
            i64::from(status_code),
        ));
        if status.is_client_error() || status.is_server_error() {
            self.timer
                .set(KeyValue::new(semconv::ERROR_TYPE, status_code.to_string()));
        }
    }

    /// Records a transport-level error outcome.
    pub(crate) fn on_error(&mut self) {
        self.timer.set(KeyValue::new(semconv::ERROR_TYPE, "_OTHER"));
    }
}

#[cfg(test)]
mod tests {
    use apollo_opentelemetry::metrics::Clock;
    use apollo_opentelemetry_test::TelemetryContext;
    use http::uri::{Authority, Scheme};
    use opentelemetry::{KeyValue, Value};

    use super::STATE_ACTIVE;
    use super::STATE_CUSTOM_CONNECTING;
    use super::STATE_IDLE;

    /// Creates a `ConnectionMetrics` with the given `record_url_scheme` flag.
    /// Must be called after `TelemetryContext::new()` is live in the test scope.
    fn make_conn_metrics(record_url_scheme: bool) -> super::ConnectionMetrics {
        let (clock, _mock) = Clock::mock();
        super::HttpMetrics::new(clock, false, false, record_url_scheme).connection_metrics()
    }

    fn find<'a>(attrs: &'a [KeyValue], key: &str) -> Option<&'a Value> {
        attrs
            .iter()
            .find(|kv| kv.key.as_str() == key)
            .map(|kv| &kv.value)
    }

    /// The three required fields are always present regardless of optional flags.
    #[test]
    fn standard_fields_always_present() {
        let _ctx = TelemetryContext::new();
        let metrics = make_conn_metrics(false);
        let attrs = metrics.connection_attrs(
            Some(http::Version::HTTP_11),
            &Scheme::HTTP,
            &Authority::from_static("example.com:8080"),
            None,
        );
        assert_eq!(
            find(&attrs, "network.protocol.version"),
            Some(&Value::from("1.1"))
        );
        assert_eq!(
            find(&attrs, "server.address"),
            Some(&Value::from("example.com"))
        );
        assert_eq!(find(&attrs, "server.port"), Some(&Value::I64(8080)));
    }

    /// `url.scheme` is absent when the flag is off.
    #[test]
    fn url_scheme_absent_by_default() {
        let _ctx = TelemetryContext::new();
        let metrics = make_conn_metrics(false);
        let attrs = metrics.connection_attrs(
            Some(http::Version::HTTP_11),
            &Scheme::HTTP,
            &Authority::from_static("example.com:80"),
            None,
        );
        assert!(find(&attrs, "url.scheme").is_none());
    }

    /// `url.scheme` is present when the flag is on.
    #[test]
    fn url_scheme_present_when_enabled() {
        let _ctx = TelemetryContext::new();
        let metrics = make_conn_metrics(true);
        let attrs = metrics.connection_attrs(
            Some(http::Version::HTTP_11),
            &Scheme::HTTP,
            &Authority::from_static("example.com:80"),
            None,
        );
        assert_eq!(find(&attrs, "url.scheme"), Some(&Value::from("http")));
    }

    /// `http.connection.state` is absent when `state` is `None`.
    #[test]
    fn state_absent_when_none() {
        let _ctx = TelemetryContext::new();
        let metrics = make_conn_metrics(false);
        let attrs = metrics.connection_attrs(
            Some(http::Version::HTTP_2),
            &Scheme::HTTPS,
            &Authority::from_static("example.com:443"),
            None,
        );
        assert!(find(&attrs, "http.connection.state").is_none());
    }

    /// `http.connection.state` is present for each valid state value.
    #[test]
    fn state_present_when_provided() {
        let _ctx = TelemetryContext::new();
        let metrics = make_conn_metrics(false);
        for state in [STATE_ACTIVE, STATE_IDLE, STATE_CUSTOM_CONNECTING] {
            let attrs = metrics.connection_attrs(
                Some(http::Version::HTTP_11),
                &Scheme::HTTP,
                &Authority::from_static("example.com:80"),
                Some(state),
            );
            assert_eq!(
                find(&attrs, "http.connection.state"),
                Some(&Value::from(state)),
                "state={state}",
            );
        }
    }

    /// `http.connection.state` is absent when no state is provided — matches the
    /// duration-histogram attribute shape.
    #[cfg(unix)]
    #[test]
    fn unix_state_absent_when_none() {
        let _ctx = TelemetryContext::new();
        let metrics = make_conn_metrics(false);
        let attrs = metrics.connection_attrs_unix("/sock", Some(http::Version::HTTP_11), None);
        assert!(find(&attrs, "http.connection.state").is_none());
    }

    /// Unix attributes: `server.address` is the literal path, `server.port` is omitted,
    /// and the supplied protocol version is recorded.
    #[cfg(unix)]
    #[test]
    fn unix_attrs_set_address_and_omit_port() {
        let _ctx = TelemetryContext::new();
        let metrics = make_conn_metrics(false);
        let attrs = metrics.connection_attrs_unix(
            "/var/run/app.sock",
            Some(http::Version::HTTP_11),
            Some(STATE_ACTIVE),
        );
        assert_eq!(
            find(&attrs, "server.address"),
            Some(&Value::from("/var/run/app.sock"))
        );
        assert!(find(&attrs, "server.port").is_none());
        assert_eq!(
            find(&attrs, "network.protocol.version"),
            Some(&Value::from("1.1"))
        );
        assert_eq!(
            find(&attrs, "http.connection.state"),
            Some(&Value::from(STATE_ACTIVE))
        );
    }

    /// HTTP/2 is recorded as the protocol version when supplied.
    #[cfg(unix)]
    #[test]
    fn unix_attrs_record_http2_version() {
        let _ctx = TelemetryContext::new();
        let metrics = make_conn_metrics(false);
        let attrs = metrics.connection_attrs_unix("/sock", Some(http::Version::HTTP_2), None);
        assert_eq!(
            find(&attrs, "network.protocol.version"),
            Some(&Value::from("2"))
        );
    }

    /// `network.protocol.version` is absent when no version is supplied — matches
    /// the duration-histogram attribute shape, which omits version-dependent
    /// attributes so cumulative histograms aren't split per version.
    #[cfg(unix)]
    #[test]
    fn unix_attrs_omit_version_when_none() {
        let _ctx = TelemetryContext::new();
        let metrics = make_conn_metrics(false);
        let attrs = metrics.connection_attrs_unix("/sock", None, None);
        assert!(find(&attrs, "network.protocol.version").is_none());
    }

    /// Unix `url.scheme` follows the same opt-in flag and is always `"unix"` when set.
    #[cfg(unix)]
    #[test]
    fn unix_url_scheme_respects_flag() {
        let _ctx = TelemetryContext::new();
        let off = make_conn_metrics(false).connection_attrs_unix("/sock", None, None);
        assert!(find(&off, "url.scheme").is_none());

        let on = make_conn_metrics(true).connection_attrs_unix("/sock", None, None);
        assert_eq!(find(&on, "url.scheme"), Some(&Value::from("unix")));
    }

    /// `network.peer.*` is absent when no peer is configured — server.* alone
    /// is sufficient for direct (non-proxied) connections per OTel semconv.
    #[test]
    fn network_peer_absent_when_unset() {
        let _ctx = TelemetryContext::new();
        let metrics = make_conn_metrics(false);
        let attrs = metrics.connection_attrs(
            Some(http::Version::HTTP_11),
            &Scheme::HTTP,
            &Authority::from_static("example.com:80"),
            None,
        );
        assert!(find(&attrs, "network.peer.address").is_none());
        assert!(find(&attrs, "network.peer.port").is_none());
    }

    /// `network.peer.*` carries the configured peer host and port, distinct from
    /// `server.*` which continues to point at the logical target.
    #[test]
    fn network_peer_present_when_set() {
        let _ctx = TelemetryContext::new();
        let metrics = make_conn_metrics(false).with_peer("proxy.example.com", 3128);
        let attrs = metrics.connection_attrs(
            Some(http::Version::HTTP_11),
            &Scheme::HTTP,
            &Authority::from_static("example.com:80"),
            None,
        );
        assert_eq!(
            find(&attrs, "network.peer.address"),
            Some(&Value::from("proxy.example.com")),
        );
        assert_eq!(find(&attrs, "network.peer.port"), Some(&Value::I64(3128)));
        // server.* still points at the logical target.
        assert_eq!(
            find(&attrs, "server.address"),
            Some(&Value::from("example.com"))
        );
        assert_eq!(find(&attrs, "server.port"), Some(&Value::I64(80)));
    }
}
