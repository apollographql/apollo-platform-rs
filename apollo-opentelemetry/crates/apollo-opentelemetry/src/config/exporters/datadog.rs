//! Datadog native agent exporter configuration.

use apollo_configuration::ErrorCollector;
use apollo_configuration::configuration;
use apollo_configuration::types::Url;
use apollo_errors::Error;
use miette::Diagnostic;

/// Validation errors for Datadog agent sampling configuration.
#[derive(Debug, Error, Diagnostic)]
pub(crate) enum AgentSamplingConfigError {
    /// `rate_feedback` is only meaningful when `agent_sampling.enabled` is also true.
    #[error("`rate_feedback: true` requires `agent_sampling.enabled: true`")]
    #[diagnostic(code(telemetry::datadog::rate_feedback_requires_agent_sampling))]
    RateFeedbackRequiresAgentSampling,
}

fn validate_agent_sampling(config: &AgentSamplingConfig, mut errors: ErrorCollector<'_>) {
    if config.rate_feedback && !config.enabled {
        errors.report(AgentSamplingConfigError::RateFeedbackRequiresAgentSampling);
    }
}

/// Sampling configuration for the Datadog agent exporter.
///
/// When `enabled` is true, the Datadog exporter receives every span so the agent can compute APM
/// metrics from the full stream. Other configured exporters continue receiving only the spans
/// selected by the base sampler.
#[configuration(validate = validate_agent_sampling)]
pub(crate) struct AgentSamplingConfig {
    /// Send all spans to the Datadog agent regardless of the configured sampling rate.
    ///
    /// Other exporters continue to receive only the spans the base sampler selects.
    #[config(default = false)]
    pub(crate) enabled: bool,

    /// Apply per-service sampling rates returned by the agent to Datadog priority tags.
    ///
    /// Requires `enabled: true`. Only available on the `datadog_agent` exporter path.
    #[config(default = false)]
    pub(crate) rate_feedback: bool,
}

/// Sampling configuration for the Datadog agent OTLP exporter.
///
/// When `enabled` is true, all spans are forwarded to the local Datadog agent's OTLP receiver
/// so the agent can compute APM metrics from the full stream.
#[configuration]
pub(crate) struct AgentOtlpSamplingConfig {
    /// Send all spans to the Datadog agent regardless of the configured sampling rate.
    ///
    /// Other exporters continue to receive only the spans the base sampler selects.
    #[config(default = false)]
    pub(crate) enabled: bool,
}

/// Datadog native agent exporter configuration.
///
/// Sends traces to the local Datadog agent over the native msgpack protocol on `/v0.4/traces`.
/// The agent handles sampling, APM metric computation, and forwarding to Datadog's backend.
#[configuration]
pub(crate) struct DatadogAgentConfig {
    /// Enable this exporter.
    #[config(default = false)]
    pub(crate) enabled: bool,

    /// Datadog agent endpoint.
    ///
    /// Default: `http://localhost:8126`
    #[config(default = "http://localhost:8126".parse::<url::Url>().unwrap().into())]
    pub(crate) endpoint: Url,

    /// Agent-side sampling configuration.
    pub(crate) agent_sampling: AgentSamplingConfig,
}

/// Datadog agent OTLP exporter configuration.
///
/// Sends traces to the local Datadog agent's OTLP HTTP receiver. The agent must have its OTLP
/// receiver enabled (`otlp_config.receiver.protocols.http.endpoint`).
#[configuration]
pub(crate) struct DatadogAgentOtlpConfig {
    /// Enable this exporter.
    #[config(default = false)]
    pub(crate) enabled: bool,

    /// Datadog agent OTLP HTTP endpoint.
    ///
    /// Default: `http://localhost:4318`
    #[config(default = "http://localhost:4318".parse::<url::Url>().unwrap().into())]
    pub(crate) endpoint: Url,

    /// Agent-side sampling configuration.
    pub(crate) agent_sampling: AgentOtlpSamplingConfig,
}

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;

    use crate::config::OpenTelemetryConfig;
    use crate::config::SpanExporter;
    use crate::config::traces::SpanProcessor;

    #[test]
    fn parse_datadog_agent_defaults() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_agent: {}
            "},
            &Default::default(),
        )
        .unwrap();

        let SpanProcessor::Batch(batch) = &config.tracer_provider.processors[0] else {
            panic!("expected Batch processor");
        };
        let SpanExporter::DatadogAgent(dd) = &batch.exporter else {
            panic!("expected DatadogAgent exporter");
        };
        assert!(!dd.enabled);
        assert_eq!(dd.endpoint.as_str(), "http://localhost:8126/");
        assert!(!dd.agent_sampling.enabled);
        assert!(!dd.agent_sampling.rate_feedback);
    }

    #[test]
    fn parse_datadog_agent_otlp_defaults() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_agent_otlp: {}
            "},
            &Default::default(),
        )
        .unwrap();

        let SpanProcessor::Batch(batch) = &config.tracer_provider.processors[0] else {
            panic!("expected Batch processor");
        };
        let SpanExporter::DatadogAgentOtlp(dd) = &batch.exporter else {
            panic!("expected DatadogAgentOtlp exporter");
        };
        assert!(!dd.enabled);
        assert_eq!(dd.endpoint.as_str(), "http://localhost:4318/");
        assert!(!dd.agent_sampling.enabled);
    }

    #[test]
    fn parse_datadog_agent_with_agent_sampling() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_agent:
                            enabled: true
                            endpoint: http://datadog-agent:8126
                            agent_sampling:
                              enabled: true
                              rate_feedback: true
            "},
            &Default::default(),
        )
        .unwrap();

        let SpanProcessor::Batch(batch) = &config.tracer_provider.processors[0] else {
            panic!("expected Batch processor");
        };
        let SpanExporter::DatadogAgent(dd) = &batch.exporter else {
            panic!("expected DatadogAgent exporter");
        };
        assert!(dd.enabled);
        assert_eq!(dd.endpoint.as_str(), "http://datadog-agent:8126/");
        assert!(dd.agent_sampling.enabled);
        assert!(dd.agent_sampling.rate_feedback);
    }

    #[test]
    fn reject_rate_feedback_without_agent_sampling() {
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_agent:
                            agent_sampling:
                              enabled: false
                              rate_feedback: true
            "},
            &Default::default(),
        );

        assert!(result.is_err());
        let err = format!("{:?}", result.unwrap_err());
        assert!(
            err.contains("rate_feedback_requires_agent_sampling")
                || err.contains("rate_feedback: true"),
            "should report rate_feedback requires agent_sampling: {err}"
        );
    }
}
