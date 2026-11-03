//! Verifies the credential each OTLP-based exporter puts on the wire, from every processor kind.
//!
//! A vendor rejects an export whose auth header is misnamed or carries the wrong value, and the
//! rejection surfaces as missing telemetry rather than a startup failure, so the receiver is the
//! only place the credential can be checked.
//!
//! Each processor kind wires its exporter through its own code path, so every fixture declares
//! `simple`, `batch` and `rate_limited` side by side: one span then produces one export per kind,
//! and a path that fails to deliver shows up as a missing export.

mod common;

use std::collections::HashMap;

use common::{CapturedOtlpSpan, MockOtlpReceiver, parse_config_with_vars};
use indoc::indoc;
use opentelemetry::trace::{Span, SpanKind, Tracer, TracerProvider as _};

use apollo_opentelemetry::{OpenTelemetryConfig, TelemetryBuilder};

const SPAN_NAME: &str = "http.server.request";
const API_KEY: &str = "test-key-123";
const INSTANCE_ID: &str = "424242";

/// Number of processors each fixture declares, and so the number of exports one span produces.
const PROCESSOR_KINDS: usize = 3;

/// Substitutes the receiver's address and the fake credentials into a config fixture.
///
/// `OTLP_TRACES_ENDPOINT` names the full signal URL for exporters that use the configured endpoint
/// verbatim; `OTLP_ENDPOINT` is the base URL for those that append `/v1/traces` themselves.
fn parse_config(yaml: &str, endpoint: &str) -> OpenTelemetryConfig {
    let traces_endpoint = format!("{endpoint}/v1/traces");
    parse_config_with_vars(
        yaml,
        &[
            ("OTLP_ENDPOINT", endpoint),
            ("OTLP_TRACES_ENDPOINT", &traces_endpoint),
            ("API_KEY", API_KEY),
            ("INSTANCE_ID", INSTANCE_ID),
        ],
    )
}

/// The spans and per-request headers a receiver collected.
struct Captured {
    spans: Vec<CapturedOtlpSpan>,
    headers: Vec<HashMap<String, String>>,
}

impl Captured {
    /// Panics unless the span arrived once per processor kind.
    fn assert_every_processor_exported(&self) {
        let names: Vec<&str> = self.spans.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names, [SPAN_NAME; PROCESSOR_KINDS],
            "each of the simple, batch and rate_limited processors should export the span once"
        );
        assert_eq!(
            self.headers.len(),
            PROCESSOR_KINDS,
            "expected one export per processor, got {} requests",
            self.headers.len()
        );
    }

    fn assert_header(&self, name: &str, value: &str) {
        for request in &self.headers {
            assert_eq!(
                request.get(name).map(String::as_str),
                Some(value),
                "expected {name}: {value} on the export, got: {request:?}"
            );
        }
    }

    fn assert_no_header(&self, name: &str) {
        for request in &self.headers {
            assert!(
                !request.contains_key(name),
                "an exporter with no credential configured sent {name}: {request:?}"
            );
        }
    }
}

/// Emits one Server span and flushes it through every exporter the config selects.
///
/// A simple processor exports as the span ends; the batching processors export on the flush, which
/// returns once they have finished, so all exports have arrived by the time this returns.
fn export_span(config: OpenTelemetryConfig) {
    let telemetry = TelemetryBuilder::new(config).build().unwrap();
    let provider = telemetry.tracer_provider().unwrap().clone();

    let tracer = provider.tracer("test");
    tracer
        .span_builder(SPAN_NAME)
        .with_kind(SpanKind::Server)
        .start(&tracer)
        .end();
    let _ = provider.force_flush();
}

/// Runs an HTTP exporter config against a mock receiver and returns what arrived.
fn export_over_http(yaml: &str) -> Captured {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let receiver = rt.block_on(MockOtlpReceiver::spawn_http());
    let config = parse_config(yaml, &receiver.endpoint());

    // Built outside the runtime: the OTLP HTTP exporters use a blocking reqwest client, which
    // panics when constructed inside one.
    export_span(config);

    Captured {
        spans: receiver.captured_spans(),
        headers: receiver.captured_headers(),
    }
}

/// Runs a gRPC exporter config against a mock receiver and returns what arrived.
async fn export_over_grpc(yaml: &str) -> Captured {
    let receiver = MockOtlpReceiver::spawn_grpc().await;
    // tonic needs a runtime at construction, so unlike the HTTP path this builds inside one.
    export_span(parse_config(yaml, &receiver.endpoint()));

    Captured {
        spans: receiver.captured_spans(),
        headers: receiver.captured_headers(),
    }
}

#[test]
fn otlp_http_sends_no_authorization_header() {
    let captured = export_over_http(indoc! {"
        tracer_provider:
          processors:
            - simple:
                exporter:
                  otlp_http:
                    endpoint: ${env.OTLP_ENDPOINT}
            - batch:
                exporter:
                  otlp_http:
                    endpoint: ${env.OTLP_ENDPOINT}
            - rate_limited:
                exporter:
                  otlp_http:
                    endpoint: ${env.OTLP_ENDPOINT}
    "});

    captured.assert_every_processor_exported();
    captured.assert_no_header("authorization");
}

#[tokio::test(flavor = "multi_thread")]
async fn otlp_grpc_sends_no_authorization_header() {
    let captured = export_over_grpc(indoc! {"
        tracer_provider:
          processors:
            - simple:
                exporter:
                  otlp_grpc:
                    endpoint: ${env.OTLP_ENDPOINT}
            - batch:
                exporter:
                  otlp_grpc:
                    endpoint: ${env.OTLP_ENDPOINT}
            - rate_limited:
                exporter:
                  otlp_grpc:
                    endpoint: ${env.OTLP_ENDPOINT}
    "})
    .await;

    captured.assert_every_processor_exported();
    captured.assert_no_header("authorization");
}

#[test]
fn honeycomb_http_sends_team_header() {
    let captured = export_over_http(indoc! {"
        tracer_provider:
          processors:
            - simple:
                exporter:
                  honeycomb_http:
                    api_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_TRACES_ENDPOINT}
            - batch:
                exporter:
                  honeycomb_http:
                    api_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_TRACES_ENDPOINT}
            - rate_limited:
                exporter:
                  honeycomb_http:
                    api_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_TRACES_ENDPOINT}
    "});

    captured.assert_every_processor_exported();
    captured.assert_header("x-honeycomb-team", API_KEY);
}

#[tokio::test(flavor = "multi_thread")]
async fn honeycomb_grpc_sends_team_header() {
    let captured = export_over_grpc(indoc! {"
        tracer_provider:
          processors:
            - simple:
                exporter:
                  honeycomb_grpc:
                    api_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_ENDPOINT}
            - batch:
                exporter:
                  honeycomb_grpc:
                    api_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_ENDPOINT}
            - rate_limited:
                exporter:
                  honeycomb_grpc:
                    api_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_ENDPOINT}
    "})
    .await;

    captured.assert_every_processor_exported();
    captured.assert_header("x-honeycomb-team", API_KEY);
}

#[test]
fn new_relic_http_sends_api_key_header() {
    let captured = export_over_http(indoc! {"
        tracer_provider:
          processors:
            - simple:
                exporter:
                  new_relic_http:
                    license_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_TRACES_ENDPOINT}
            - batch:
                exporter:
                  new_relic_http:
                    license_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_TRACES_ENDPOINT}
            - rate_limited:
                exporter:
                  new_relic_http:
                    license_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_TRACES_ENDPOINT}
    "});

    captured.assert_every_processor_exported();
    captured.assert_header("api-key", API_KEY);
}

#[tokio::test(flavor = "multi_thread")]
async fn new_relic_grpc_sends_api_key_header() {
    let captured = export_over_grpc(indoc! {"
        tracer_provider:
          processors:
            - simple:
                exporter:
                  new_relic_grpc:
                    license_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_ENDPOINT}
            - batch:
                exporter:
                  new_relic_grpc:
                    license_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_ENDPOINT}
            - rate_limited:
                exporter:
                  new_relic_grpc:
                    license_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_ENDPOINT}
    "})
    .await;

    captured.assert_every_processor_exported();
    captured.assert_header("api-key", API_KEY);
}

#[test]
fn grafana_cloud_sends_basic_authorization_header() {
    use base64::Engine;

    let captured = export_over_http(indoc! {"
        tracer_provider:
          processors:
            - simple:
                exporter:
                  grafana_cloud:
                    instance_id: ${env.INSTANCE_ID}
                    api_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_TRACES_ENDPOINT}
            - batch:
                exporter:
                  grafana_cloud:
                    instance_id: ${env.INSTANCE_ID}
                    api_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_TRACES_ENDPOINT}
            - rate_limited:
                exporter:
                  grafana_cloud:
                    instance_id: ${env.INSTANCE_ID}
                    api_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_TRACES_ENDPOINT}
    "});

    captured.assert_every_processor_exported();
    captured.assert_header(
        "authorization",
        &format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(format!("{INSTANCE_ID}:{API_KEY}"))
        ),
    );
}

#[test]
fn datadog_otlp_http_sends_api_key_header() {
    let captured = export_over_http(indoc! {"
        tracer_provider:
          processors:
            - simple:
                exporter:
                  datadog_otlp_http:
                    api_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_TRACES_ENDPOINT}
            - batch:
                exporter:
                  datadog_otlp_http:
                    api_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_TRACES_ENDPOINT}
            - rate_limited:
                exporter:
                  datadog_otlp_http:
                    api_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_TRACES_ENDPOINT}
    "});

    captured.assert_every_processor_exported();
    captured.assert_header("dd-api-key", API_KEY);
}

#[tokio::test(flavor = "multi_thread")]
async fn datadog_otlp_grpc_sends_api_key_header() {
    let captured = export_over_grpc(indoc! {"
        tracer_provider:
          processors:
            - simple:
                exporter:
                  datadog_otlp_grpc:
                    api_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_ENDPOINT}
            - batch:
                exporter:
                  datadog_otlp_grpc:
                    api_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_ENDPOINT}
            - rate_limited:
                exporter:
                  datadog_otlp_grpc:
                    api_key: ${env.API_KEY}
                    endpoint: ${env.OTLP_ENDPOINT}
    "})
    .await;

    captured.assert_every_processor_exported();
    captured.assert_header("dd-api-key", API_KEY);
}
