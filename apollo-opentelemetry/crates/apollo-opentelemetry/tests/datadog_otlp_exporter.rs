//! End-to-end tests for the Datadog OTLP exporters.
//!
//! The Datadog processors decide which spans reach these exporters and add `_dd.measured`; span
//! naming and error tags are left to Datadog's OTLP ingestion. What reaches the collector is the
//! only place their effect on these paths can be observed.

mod common;

use common::{MockOtlpReceiver, parse_config_with_vars};
use indoc::indoc;
use opentelemetry::trace::{Span, SpanKind, Tracer, TracerProvider as _};

use apollo_opentelemetry::TelemetryBuilder;

/// OTLP `SpanKind::Server`.
const OTLP_SERVER: i32 = 2;
/// OTLP `SpanKind::Internal`.
const OTLP_INTERNAL: i32 = 1;

/// Emits one Server span named `http.server.request` through the given exporter config.
fn export_server_span(yaml: &str, endpoint: &str) {
    let config = parse_config_with_vars(yaml, &[("OTLP_ENDPOINT", endpoint)]);
    let telemetry = TelemetryBuilder::new(config).build().unwrap();
    let provider = telemetry.tracer_provider().unwrap().clone();

    let tracer = provider.tracer("test");
    tracer
        .span_builder("http.server.request")
        .with_kind(SpanKind::Server)
        .with_attributes([opentelemetry::KeyValue::new("http.request.method", "GET")])
        .start(&tracer)
        .end();
    let _ = provider.force_flush();
}

/// `opentelemetry-otlp` uses a programmatically supplied endpoint verbatim rather than appending a
/// signal path, so a `datadog_otlp_http` endpoint must name the full URL — as the real Datadog
/// intake endpoints do.
fn traces_url(endpoint: &str) -> String {
    format!("{endpoint}/v1/traces")
}

const HTTP_CONFIG: &str = indoc! {"
    resource:
      attributes:
        - name: service.name
          value: my-service
    tracer_provider:
      processors:
        - batch:
            exporter:
              datadog_otlp_http:
                api_key: test-api-key
                endpoint: ${env.OTLP_ENDPOINT}
"};

const GRPC_CONFIG: &str = indoc! {"
    resource:
      attributes:
        - name: service.name
          value: my-service
    tracer_provider:
      processors:
        - batch:
            exporter:
              datadog_otlp_grpc:
                api_key: test-api-key
                endpoint: ${env.OTLP_ENDPOINT}
"};

#[test]
fn http_span_carries_measuring_but_not_naming() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let receiver = rt.block_on(MockOtlpReceiver::spawn_http());
    let endpoint = receiver.endpoint();

    // Built outside the runtime: the OTLP HTTP exporter uses a blocking reqwest client, which
    // panics when constructed inside one.
    export_server_span(HTTP_CONFIG, &traces_url(&endpoint));

    rt.block_on(async {
        let spans = receiver.captured_spans();
        let span = spans
            .iter()
            .find(|s| s.name == "http.server.request")
            .expect("no span reached the receiver");

        assert_eq!(span.kind, OTLP_SERVER);
        assert_eq!(
            span.attributes.get("operation.name"),
            None,
            "Datadog derives the operation name for OTLP spans itself"
        );
        assert_eq!(
            span.attributes.get("_dd.measured").map(String::as_str),
            Some("1"),
            "a Server span is an observable interaction, so it is measured"
        );
        assert_eq!(
            span.resource_attributes
                .get("service.name")
                .map(String::as_str),
            Some("my-service")
        );
    });
}

#[test]
fn http_internal_span_is_not_measured() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let receiver = rt.block_on(MockOtlpReceiver::spawn_http());
    let endpoint = receiver.endpoint();

    let config = parse_config_with_vars(HTTP_CONFIG, &[("OTLP_ENDPOINT", &traces_url(&endpoint))]);
    let telemetry = TelemetryBuilder::new(config).build().unwrap();
    let provider = telemetry.tracer_provider().unwrap().clone();
    provider.tracer("test").in_span("internal.work", |_cx| {});
    let _ = provider.force_flush();

    rt.block_on(async {
        let spans = receiver.captured_spans();
        let span = spans
            .iter()
            .find(|s| s.kind == OTLP_INTERNAL)
            .expect("no internal span reached the receiver");
        assert_eq!(
            span.attributes.get("_dd.measured").map(String::as_str),
            Some("0"),
            "Internal spans are implementation detail and generate no RED metrics"
        );
    });
}

/// A rejected export must not take the process down, and the payload must have been well-formed
/// enough for the collector to decode before it rejected it.
#[test]
fn http_export_survives_a_rejected_request() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let receiver = rt.block_on(MockOtlpReceiver::spawn_http());
    let endpoint = receiver.endpoint();
    receiver.set_response_status(403);

    export_server_span(HTTP_CONFIG, &traces_url(&endpoint));

    rt.block_on(async {
        assert!(
            receiver
                .captured_spans()
                .iter()
                .any(|s| s.name == "http.server.request"),
            "the exporter should have sent a decodable payload before the rejection"
        );
    });
}

/// The API key is the only credential these exporters carry, and it is configured rather than read
/// from the environment, so a test has to see it arrive.
#[test]
fn http_injects_the_dd_api_key_header() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let receiver = rt.block_on(MockOtlpReceiver::spawn_http());
    let endpoint = receiver.endpoint();

    export_server_span(HTTP_CONFIG, &traces_url(&endpoint));

    rt.block_on(async {
        let headers = receiver.captured_headers();
        assert!(!headers.is_empty(), "no export reached the receiver");
        assert!(
            headers
                .iter()
                .any(|h| h.get("dd-api-key").map(String::as_str) == Some("test-api-key")),
            "expected dd-api-key on the export, got: {headers:?}"
        );
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn grpc_span_carries_measuring_but_not_naming() {
    let receiver = MockOtlpReceiver::spawn_grpc().await;
    let endpoint = receiver.endpoint();

    // tonic needs a runtime at construction, so unlike the HTTP path this builds inside one.
    let config = parse_config_with_vars(GRPC_CONFIG, &[("OTLP_ENDPOINT", &endpoint)]);
    let telemetry = TelemetryBuilder::new(config).build().unwrap();
    let provider = telemetry.tracer_provider().unwrap().clone();

    let tracer = provider.tracer("test");
    tracer
        .span_builder("http.server.request")
        .with_kind(SpanKind::Server)
        .with_attributes([opentelemetry::KeyValue::new("http.request.method", "GET")])
        .start(&tracer)
        .end();
    let _ = provider.force_flush();

    let spans = receiver.captured_spans();
    let span = spans
        .iter()
        .find(|s| s.name == "http.server.request")
        .expect("no span reached the gRPC receiver");

    assert_eq!(span.kind, OTLP_SERVER);
    assert_eq!(span.attributes.get("operation.name"), None);
    assert_eq!(
        span.attributes.get("_dd.measured").map(String::as_str),
        Some("1")
    );

    assert!(
        receiver
            .captured_headers()
            .iter()
            .any(|h| h.get("dd-api-key").map(String::as_str) == Some("test-api-key")),
        "the gRPC exporter should send the API key as request metadata"
    );
}

/// Emits one Server span through `datadog_otlp_http` with the `always_off` sampler, optionally
/// with an API key, and returns the spans the receiver got.
fn export_unsampled_span(api_key: Option<&str>) -> Vec<common::CapturedOtlpSpan> {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let receiver = rt.block_on(MockOtlpReceiver::spawn_http());
    let yaml = match api_key {
        Some(_) => indoc! {"
            tracer_provider:
              sampler: always_off
              processors:
                - simple:
                    exporter:
                      datadog_otlp_http:
                        api_key: ${env.API_KEY}
                        endpoint: ${env.OTLP_ENDPOINT}
        "},
        None => indoc! {"
            tracer_provider:
              sampler: always_off
              processors:
                - simple:
                    exporter:
                      datadog_otlp_http:
                        endpoint: ${env.OTLP_ENDPOINT}
        "},
    };
    let config = parse_config_with_vars(
        yaml,
        &[
            ("OTLP_ENDPOINT", &traces_url(&receiver.endpoint())),
            ("API_KEY", api_key.unwrap_or_default()),
        ],
    );
    let telemetry = TelemetryBuilder::new(config).build().unwrap();
    let provider = telemetry.tracer_provider().unwrap().clone();
    let tracer = provider.tracer("test");
    tracer
        .span_builder("unsampled")
        .with_kind(SpanKind::Server)
        .start(&tracer)
        .end();
    receiver.captured_spans()
}

/// Without an API key the endpoint is a local agent, which needs every span to compute APM
/// metrics, so even a span the sampler dropped arrives, tagged so the agent drops the trace.
#[test]
fn local_agent_receives_unsampled_spans_with_a_drop_priority() {
    let spans = export_unsampled_span(None);
    let span = spans
        .iter()
        .find(|s| s.name == "unsampled")
        .expect("the local agent should receive the unsampled span");
    assert_eq!(
        span.attributes
            .get("_sampling_priority_v1")
            .map(String::as_str),
        Some("0")
    );
}

/// With an API key the endpoint is Datadog's cloud intake, which bills for every span it ingests,
/// so spans the sampler dropped never leave the process.
#[test]
fn cloud_intake_receives_only_sampled_spans() {
    let spans = export_unsampled_span(Some("test-api-key"));
    assert!(
        spans.is_empty(),
        "the cloud intake should not receive spans the sampler dropped, got {spans:?}"
    );
}
