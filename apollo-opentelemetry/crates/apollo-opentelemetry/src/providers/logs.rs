//! Logger provider builder.
//!
//! See the [OpenTelemetry Logs SDK specification](https://opentelemetry.io/docs/specs/otel/logs/sdk/)
//! for details.

use opentelemetry_sdk::Resource;
use opentelemetry_sdk::logs::{LoggerProviderBuilder, SdkLoggerProvider};

use crate::InitError;
use crate::config::{LogExporter, LogRecordProcessor, OpenTelemetryConfig};

/// Build a LoggerProvider from configuration.
pub(crate) fn build_logger_provider(
    config: &OpenTelemetryConfig,
    mut builder: LoggerProviderBuilder,
) -> Result<SdkLoggerProvider, InitError> {
    // Set resource if configured
    if let Some(resource_config) = &config.resource {
        let resource: Resource = resource_config.into();
        builder = builder.with_resource(resource);
    }

    // Apply logger-specific config if present
    if let Some(logger_config) = &config.logger_provider {
        // Add processors from config
        for processor in &logger_config.processors {
            builder = add_log_processor(builder, processor)?;
        }
    }

    Ok(builder.build())
}

fn add_log_processor(
    builder: LoggerProviderBuilder,
    config: &LogRecordProcessor,
) -> Result<LoggerProviderBuilder, InitError> {
    match config {
        LogRecordProcessor::Batch(batch_config) => {
            add_batch_log_processor(builder, &batch_config.exporter)
        }
        LogRecordProcessor::Simple(simple_config) => {
            add_simple_log_processor(builder, &simple_config.exporter)
        }
    }
}

fn add_simple_log_processor(
    #[allow(unused_variables)] builder: LoggerProviderBuilder,
    exporter_config: &LogExporter,
) -> Result<LoggerProviderBuilder, InitError> {
    match exporter_config {
        #[cfg(feature = "otlp")]
        LogExporter::OtlpHttp(config) => {
            let exporter = crate::exporters::otlp::build_otlp_log_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "otlp")]
        LogExporter::OtlpGrpc(config) => {
            let exporter = crate::exporters::otlp::build_otlp_grpc_log_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "honeycomb")]
        LogExporter::HoneycombHttp(config) => {
            let exporter = crate::exporters::honeycomb::build_http_log_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "honeycomb")]
        LogExporter::HoneycombGrpc(config) => {
            let exporter = crate::exporters::honeycomb::build_grpc_log_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "new-relic")]
        LogExporter::NewRelicHttp(config) => {
            let exporter = crate::exporters::new_relic::build_http_log_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "new-relic")]
        LogExporter::NewRelicGrpc(config) => {
            let exporter = crate::exporters::new_relic::build_grpc_log_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "grafana-cloud")]
        LogExporter::GrafanaCloud(config) => {
            let exporter = crate::exporters::grafana_cloud::build_log_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "datadog-otlp")]
        LogExporter::DatadogOtlp(config) => {
            let exporter = crate::exporters::datadog_otlp::build_log_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        _ => Err(exporter_not_enabled(exporter_config)),
    }
}

fn add_batch_log_processor(
    #[allow(unused_variables)] builder: LoggerProviderBuilder,
    exporter_config: &LogExporter,
) -> Result<LoggerProviderBuilder, InitError> {
    match exporter_config {
        #[cfg(feature = "otlp")]
        LogExporter::OtlpHttp(config) => {
            let exporter = crate::exporters::otlp::build_otlp_log_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "otlp")]
        LogExporter::OtlpGrpc(config) => {
            let exporter = crate::exporters::otlp::build_otlp_grpc_log_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "honeycomb")]
        LogExporter::HoneycombHttp(config) => {
            let exporter = crate::exporters::honeycomb::build_http_log_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "honeycomb")]
        LogExporter::HoneycombGrpc(config) => {
            let exporter = crate::exporters::honeycomb::build_grpc_log_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "new-relic")]
        LogExporter::NewRelicHttp(config) => {
            let exporter = crate::exporters::new_relic::build_http_log_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "new-relic")]
        LogExporter::NewRelicGrpc(config) => {
            let exporter = crate::exporters::new_relic::build_grpc_log_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "grafana-cloud")]
        LogExporter::GrafanaCloud(config) => {
            let exporter = crate::exporters::grafana_cloud::build_log_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "datadog-otlp")]
        LogExporter::DatadogOtlp(config) => {
            let exporter = crate::exporters::datadog_otlp::build_log_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        _ => Err(exporter_not_enabled(exporter_config)),
    }
}

fn exporter_not_enabled(exporter: &LogExporter) -> InitError {
    let (name, feature) = match exporter {
        LogExporter::OtlpHttp(_) | LogExporter::OtlpGrpc(_) => ("OTLP", "otlp"),
        LogExporter::DatadogOtlp(_) => ("Datadog OTLP", "datadog-otlp"),
        LogExporter::NewRelicHttp(_) | LogExporter::NewRelicGrpc(_) => ("New Relic", "new-relic"),
        LogExporter::HoneycombHttp(_) | LogExporter::HoneycombGrpc(_) => ("Honeycomb", "honeycomb"),
        LogExporter::GrafanaCloud(_) => ("Grafana Cloud", "grafana-cloud"),
        LogExporter::Console(_) => ("Console", "console"),
    };
    InitError::Exporter {
        exporter: name.to_string(),
        reason: format!("Enable the '{feature}' feature to use this exporter"),
    }
}

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;
    use opentelemetry_sdk::logs::SdkLoggerProvider;

    use super::*;

    #[test]
    fn build_logger_provider_with_otlp_http() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                logger_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkLoggerProvider::builder();
        let result = build_logger_provider(&config, builder);
        assert!(result.is_ok());
    }

    #[test]
    fn build_logger_provider_with_resource() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                resource:
                  attributes:
                    - name: service.name
                      value: test-service
                logger_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkLoggerProvider::builder();
        let result = build_logger_provider(&config, builder);
        assert!(result.is_ok());
    }

    #[test]
    fn build_logger_provider_with_simple_processor() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                logger_provider:
                  processors:
                    - simple:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkLoggerProvider::builder();
        let result = build_logger_provider(&config, builder);
        assert!(result.is_ok());
    }
}
