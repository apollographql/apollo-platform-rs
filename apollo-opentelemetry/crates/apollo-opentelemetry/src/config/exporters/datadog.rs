//! Datadog native agent exporter configuration.

use apollo_configuration::configuration;
use apollo_configuration::types::Url;

/// Datadog native agent exporter configuration.
///
/// Reserved for the native exporter to the local Datadog agent, which is not implemented yet:
/// selecting it fails at startup.
#[configuration]
pub(crate) struct DatadogNativeConfig {
    /// Datadog agent endpoint.
    ///
    /// Default: `http://localhost:8126`
    #[config(default = "http://localhost:8126".parse::<url::Url>().unwrap().into())]
    pub(crate) endpoint: Url,
}

#[cfg(test)]
mod tests {
    use apollo_configuration::ConfigParser;

    use crate::config::OpenTelemetryConfig;
    use crate::config::SpanExporter;
    use crate::config::traces::SpanProcessor;

    #[test]
    fn parse_datadog_native_defaults() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_native: {}
            "})
            .unwrap();

        let SpanProcessor::Batch(batch) = &config.tracer_provider.processors[0] else {
            panic!("expected Batch processor");
        };
        let SpanExporter::DatadogNative(dd) = &batch.exporter else {
            panic!("expected DatadogNative exporter");
        };
        assert_eq!(dd.endpoint.as_str(), "http://localhost:8126/");
    }
}
