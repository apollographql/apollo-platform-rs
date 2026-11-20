//! Verifies that a failing exporter's WARN stays out of the OpenTelemetry log pipeline when the
//! application forwards `log` records into `tracing` and routes `tracing` into it with
//! `with_tracing_bridge()`.
//!
//! The test installs `LogTracer` itself, as `tracing-subscriber`'s `tracing-log` feature would
//! inside `try_init`. Through the bridge, a WARN logged inside a `simple` span processor's export
//! reaches a `simple` log processor, whose nested export panics. This runs in its own test binary
//! because `LogTracer` and the bridge install the process-wide `log` logger and `tracing`
//! subscriber.

mod common;

use std::net::TcpListener;

use common::parse_config_with_vars;
use indoc::indoc;
use opentelemetry::trace::{Tracer, TracerProvider as _};
use opentelemetry_sdk::logs::InMemoryLogExporter;
use tracing_log::LogTracer;

use apollo_opentelemetry::TelemetryBuilder;

#[test]
fn failing_simple_span_exporter_does_not_log_through_the_bridge() {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let config = parse_config_with_vars(
        indoc! {"
            tracer_provider:
              processors:
                - simple:
                    exporter:
                      otlp_http:
                        endpoint: ${env.ENDPOINT}
        "},
        &[("ENDPOINT", &format!("http://127.0.0.1:{port}"))],
    );
    LogTracer::init().unwrap();
    let logs = InMemoryLogExporter::default();
    let telemetry = TelemetryBuilder::new(config)
        .with_simple_log_exporter(logs.clone())
        .with_tracing_bridge()
        .build()
        .unwrap();

    telemetry
        .tracer_provider()
        .unwrap()
        .tracer("test")
        .in_span("op", |_cx| {});
    log::warn!("bridge still delivers application logs");

    let bodies: Vec<String> = logs
        .get_emitted_logs()
        .unwrap()
        .iter()
        .filter_map(|log| log.record.body().map(|body| format!("{body:?}")))
        .collect();
    assert!(
        bodies
            .iter()
            .any(|body| body.contains("bridge still delivers application logs")),
        "{bodies:?}"
    );
    assert!(
        !bodies.iter().any(|body| body.contains("export failed")),
        "{bodies:?}"
    );
}
