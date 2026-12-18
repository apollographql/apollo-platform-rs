//! Span exporters and processors added in code receive only the spans the configured sampler
//! kept, whether or not a local Datadog agent receives the full stream.

mod common;

use common::parse_config_with_vars;
use opentelemetry::trace::{Tracer, TracerProvider as _};
use opentelemetry_sdk::trace::{BatchSpanProcessor, InMemorySpanExporter};

use apollo_opentelemetry::{OpenTelemetryConfig, TelemetryBuilder};

/// How the in-memory exporter is added to the builder.
#[derive(Clone, Copy)]
enum AddedWith {
    BatchSpanExporter,
    SpanProcessor,
}

/// Builds telemetry from `config` plus an in-memory exporter added in code, emits one span, and
/// returns how many spans the in-memory exporter received.
fn spans_received_by_code_added_exporter(config: OpenTelemetryConfig, added: AddedWith) -> usize {
    let exporter = InMemorySpanExporter::default();
    let builder = TelemetryBuilder::new(config);
    let builder = match added {
        AddedWith::BatchSpanExporter => builder.with_batch_span_exporter(exporter.clone()),
        AddedWith::SpanProcessor => {
            builder.with_span_processor(BatchSpanProcessor::builder(exporter.clone()).build())
        }
    };
    let mut telemetry = builder.build().unwrap();
    let provider = telemetry.tracer_provider().unwrap().clone();

    provider.tracer("test").start("request");
    provider.force_flush().unwrap();
    let received = exporter.get_finished_spans().unwrap().len();

    telemetry.shutdown();
    received
}

#[test]
fn without_datadog_rejected_spans_stay_away_from_code_added_exporters() {
    for added in [AddedWith::BatchSpanExporter, AddedWith::SpanProcessor] {
        let config = parse_config_with_vars("tracer_provider:\n  sampler: always_off\n", &[]);
        assert_eq!(spans_received_by_code_added_exporter(config, added), 0);
    }
}

#[cfg(feature = "datadog-otlp")]
mod with_a_local_datadog_agent {
    use super::*;
    use common::MockOtlpReceiver;
    use indoc::indoc;

    /// A keyless `datadog_otlp_http` exporter, which receives the full stream.
    const AGENT_CONFIG: &str = indoc! {"
        tracer_provider:
          sampler: ${env.SAMPLER}
          processors:
            - batch:
                exporter:
                  datadog_otlp_http:
                    endpoint: ${env.OTLP_ENDPOINT}
    "};

    /// Returns how many spans the code-added exporter and the agent received.
    fn spans_received(sampler: &str, added: AddedWith) -> (usize, usize) {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let agent = rt.block_on(MockOtlpReceiver::spawn_http());
        let endpoint = format!("{}/v1/traces", agent.endpoint());
        let config = parse_config_with_vars(
            AGENT_CONFIG,
            &[("SAMPLER", sampler), ("OTLP_ENDPOINT", &endpoint)],
        );

        // Built outside the runtime: the OTLP HTTP exporter uses a blocking reqwest client, which
        // panics when constructed inside one.
        let code_added = spans_received_by_code_added_exporter(config, added);
        (code_added, agent.captured_spans().len())
    }

    #[test]
    fn rejected_spans_reach_the_agent_but_not_code_added_exporters() {
        for added in [AddedWith::BatchSpanExporter, AddedWith::SpanProcessor] {
            assert_eq!(spans_received("always_off", added), (0, 1));
        }
    }

    #[test]
    fn sampled_spans_reach_both() {
        for added in [AddedWith::BatchSpanExporter, AddedWith::SpanProcessor] {
            assert_eq!(spans_received("always_on", added), (1, 1));
        }
    }
}
