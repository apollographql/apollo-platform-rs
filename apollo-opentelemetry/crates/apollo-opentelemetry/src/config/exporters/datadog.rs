//! Datadog native agent exporter configuration.

use apollo_configuration::configuration;
use apollo_configuration::types::Url;

/// Adaptive rate feedback configuration for the `datadog_native` exporter.
#[configuration]
pub(crate) struct AgentSamplingConfig {
    /// Apply per-service sampling rates returned by the agent to Datadog priority tags.
    ///
    /// Only available on the `datadog_native` exporter path.
    #[config(default = false)]
    pub(crate) rate_feedback: bool,
}

/// Datadog native agent exporter configuration.
///
/// Sends traces to the local Datadog agent over the native msgpack protocol on `/v0.5/traces`.
/// The agent handles sampling, APM metric computation, and forwarding to Datadog's backend.
#[configuration]
pub(crate) struct DatadogNativeConfig {
    /// Datadog agent endpoint.
    ///
    /// Default: `http://localhost:8126`
    #[config(default = "http://localhost:8126".parse::<url::Url>().unwrap().into())]
    pub(crate) endpoint: Url,

    /// Agent-side sampling configuration.
    pub(crate) agent_sampling: AgentSamplingConfig,
}

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;

    use crate::config::OpenTelemetryConfig;
    use crate::config::SpanExporter;
    use crate::config::traces::SpanProcessor;

    #[test]
    fn parse_datadog_native_defaults() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_native: {}
            "},
            &Default::default(),
        )
        .unwrap();

        let SpanProcessor::Batch(batch) = &config.tracer_provider.processors[0] else {
            panic!("expected Batch processor");
        };
        let SpanExporter::DatadogNative(dd) = &batch.exporter else {
            panic!("expected DatadogNative exporter");
        };
        assert_eq!(dd.endpoint.as_str(), "http://localhost:8126/");
        assert!(!dd.agent_sampling.rate_feedback);
    }

    #[test]
    fn parse_datadog_native_with_rate_feedback() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_native:
                            endpoint: http://datadog-agent:8126
                            agent_sampling:
                              rate_feedback: true
            "},
            &Default::default(),
        )
        .unwrap();

        let SpanProcessor::Batch(batch) = &config.tracer_provider.processors[0] else {
            panic!("expected Batch processor");
        };
        let SpanExporter::DatadogNative(dd) = &batch.exporter else {
            panic!("expected DatadogNative exporter");
        };
        assert_eq!(dd.endpoint.as_str(), "http://datadog-agent:8126/");
        assert!(dd.agent_sampling.rate_feedback);
    }
}
