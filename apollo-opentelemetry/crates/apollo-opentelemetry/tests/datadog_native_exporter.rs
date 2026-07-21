// The Datadog native exporter uses reqwest::blocking::Client, which creates its own
// internal tokio runtime. That runtime cannot be initialized from within an existing
// tokio async context (it panics on drop). Tests therefore:
// 1. Spin up async infrastructure (mock agent) on a dedicated runtime
// 2. Build the exporter and provider OUTSIDE of any async context
// 3. Drive export via force_flush, which uses the batch processor's OS thread
// 4. Re-enter the async runtime only for assertions
mod common;

use apollo_configuration::ParseYamlOptions;
use apollo_configuration::expansion::MapVariables;
use common::MockDatadogAgent;
use indoc::indoc;
use opentelemetry::trace::{Span, SpanKind, Tracer, TracerProvider as _};

use apollo_opentelemetry::{OpenTelemetryConfig, TelemetryBuilder};

fn parse_config(yaml: &str, vars: &[(&str, &str)]) -> OpenTelemetryConfig {
    let variables = vars
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    apollo_configuration::parse_yaml(
        yaml,
        &ParseYamlOptions::default().variables(MapVariables(variables)),
    )
    .expect("valid config")
}

#[test]
fn exports_span_to_datadog_agent() {
    // Step 1: start the mock agent in its own async runtime.
    let rt = tokio::runtime::Runtime::new().unwrap();
    let agent = rt.block_on(MockDatadogAgent::spawn());
    let endpoint = agent.endpoint();

    // Step 2: build the provider OUTSIDE any async context so that
    //         reqwest::blocking::Client::new() can initialise safely.
    let config = parse_config(
        indoc! {"
            tracer_provider:
              processors:
                - batch:
                    exporter:
                      datadog_native:
                        endpoint: ${env.AGENT_ENDPOINT}
        "},
        &[("AGENT_ENDPOINT", &endpoint)],
    );
    let telemetry = TelemetryBuilder::new(config).build().unwrap();
    let provider = telemetry.tracer_provider().unwrap().clone();

    // Step 3: emit a span and flush (batch processor OS thread exports).
    provider.tracer("test").in_span("my.operation", |_cx| {});
    let _ = provider.force_flush();

    // Step 4: verify via the async runtime.
    rt.block_on(async {
        let spans = agent.captured_spans();
        assert!(
            !spans.is_empty(),
            "expected at least one span to be captured"
        );
        // In the Datadog native format the OTel span name maps to the `resource` field
        // (the operation / route displayed in Datadog APM). The `name` field holds the
        // instrumentation scope name.
        assert!(
            spans.iter().any(|s| s.resource.contains("my.operation")),
            "expected resource containing 'my.operation', got: {:?}",
            spans.iter().map(|s| &s.resource).collect::<Vec<_>>()
        );
        // DatadogMeasuredProcessor injects _dd.measured into metrics; Internal spans get 0.
        for s in &spans {
            assert!(
                s.metrics.contains_key("_dd.measured"),
                "span missing _dd.measured metric: {:?}",
                s
            );
        }
        // DatadogSpanRenamingProcessor sets operation.name in meta.
        assert!(
            spans.iter().any(|s| s
                .meta
                .get("operation.name")
                .map(|v| v.contains("my.operation"))
                .unwrap_or(false)),
            "expected operation.name containing 'my.operation' in meta: {:?}",
            spans
                .iter()
                .map(|s| s.meta.get("operation.name"))
                .collect::<Vec<_>>()
        );
    });
}

#[test]
fn server_span_carries_measured_1_and_naming_attributes() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let agent = rt.block_on(MockDatadogAgent::spawn());
    let endpoint = agent.endpoint();

    let config = parse_config(
        indoc! {"
            tracer_provider:
              processors:
                - batch:
                    exporter:
                      datadog_native:
                        endpoint: ${env.AGENT_ENDPOINT}
        "},
        &[("AGENT_ENDPOINT", &endpoint)],
    );
    let telemetry = TelemetryBuilder::new(config).build().unwrap();
    let provider = telemetry.tracer_provider().unwrap().clone();

    let tracer = provider.tracer("test");
    tracer
        .span_builder("http.server.request")
        .with_kind(SpanKind::Server)
        .start(&tracer)
        .end();
    let _ = provider.force_flush();

    rt.block_on(async {
        let spans = agent.captured_spans();
        let s = spans
            .iter()
            .find(|s| s.resource.contains("http.server.request"))
            .expect("no span with resource 'http.server.request'");

        // Server span → _dd.measured = 1
        assert_eq!(
            s.metrics.get("_dd.measured").copied(),
            Some(1.0),
            "_dd.measured should be 1 for a Server span"
        );
        // operation.name set by the span renaming processor
        assert_eq!(
            s.meta.get("operation.name").map(String::as_str),
            Some("http.server.request"),
            "operation.name should equal the span name at creation"
        );
    });
}

#[test]
fn span_carries_service_field() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let agent = rt.block_on(MockDatadogAgent::spawn());
    let endpoint = agent.endpoint();

    let config = parse_config(
        indoc! {"
            resource:
              attributes:
                - name: service.name
                  value: my-service
            tracer_provider:
              processors:
                - batch:
                    exporter:
                      datadog_native:
                        endpoint: ${env.AGENT_ENDPOINT}
        "},
        &[("AGENT_ENDPOINT", &endpoint)],
    );
    let telemetry = TelemetryBuilder::new(config).build().unwrap();
    let provider = telemetry.tracer_provider().unwrap().clone();

    provider.tracer("test").in_span("svc.op", |_cx| {});
    let _ = provider.force_flush();

    rt.block_on(async {
        let spans = agent.captured_spans();
        assert!(
            spans.iter().any(|s| s.service == "my-service"),
            "expected service='my-service', got: {:?}",
            spans.iter().map(|s| &s.service).collect::<Vec<_>>()
        );
    });
}
