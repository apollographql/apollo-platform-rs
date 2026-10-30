//! Integration tests for registering the global providers.
//!
//! Unit tests build the crate with `cfg(test)`, which skips global registration so tests don't
//! share state. This file is its own test binary, so it can register globals safely.

use std::collections::HashMap;

use apollo_configuration::ConfigParser;
use apollo_opentelemetry::{OpenTelemetryConfig, Telemetry};
use opentelemetry::Context;
use opentelemetry::trace::{TraceContextExt, Tracer};
use opentelemetry_sdk::metrics::{InMemoryMetricExporter, PeriodicReader};
use opentelemetry_sdk::trace::InMemorySpanExporter;

// One test, because the globals are shared by every test in this binary.
#[test]
fn builder_registers_global_providers() {
    let config: OpenTelemetryConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(indoc::indoc! {"
            propagator:
              composite:
                - tracecontext
        "})
        .unwrap();
    let span_exporter = InMemorySpanExporter::default();
    let metric_exporter = InMemoryMetricExporter::default();

    let telemetry = Telemetry::builder(config)
        .with_simple_span_exporter(span_exporter.clone())
        .with_periodic_reader(PeriodicReader::builder(metric_exporter.clone()).build())
        .with_global_tracer_provider()
        .with_global_meter_provider()
        .with_global_propagator()
        .build()
        .unwrap();

    let tracer = opentelemetry::global::tracer("test");
    let span = tracer.start("global-span");
    let cx = Context::current_with_span(span);

    let mut carrier = HashMap::new();
    opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.inject_context(&cx, &mut carrier);
    });
    let trace_id = cx.span().span_context().trace_id();
    assert!(
        carrier["traceparent"].contains(&trace_id.to_string()),
        "traceparent {:?} doesn't carry trace id {trace_id}",
        carrier["traceparent"]
    );

    cx.span().end();
    let spans = span_exporter.get_finished_spans().unwrap();
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].name, "global-span");

    opentelemetry::global::meter("test")
        .u64_counter("global_counter")
        .build()
        .add(1, &[]);
    telemetry.meter_provider().unwrap().force_flush().unwrap();
    let metrics = metric_exporter.get_finished_metrics().unwrap();
    let names: Vec<_> = metrics
        .iter()
        .flat_map(|rm| rm.scope_metrics())
        .flat_map(|sm| sm.metrics())
        .map(|m| m.name())
        .collect();
    assert_eq!(names, ["global_counter"]);
}
