//! Logger provider builder.
//!
//! See the [OpenTelemetry Logs SDK specification](https://opentelemetry.io/docs/specs/otel/logs/sdk/)
//! for details.

use opentelemetry_sdk::Resource;
use opentelemetry_sdk::logs::{LoggerProviderBuilder, SdkLoggerProvider};

use crate::InitError;
use crate::config::{LogExporter, LogRecordProcessor, OpenTelemetryConfig};
use crate::error::ExporterKind;

/// Build a LoggerProvider from configuration.
pub(crate) fn build_logger_provider(
    config: &OpenTelemetryConfig,
    mut builder: LoggerProviderBuilder,
) -> Result<SdkLoggerProvider, InitError> {
    // Set resource if configured
    let resource: Resource = (&config.resource).into();
    builder = builder.with_resource(resource);

    for processor in &config.logger_provider.processors {
        builder = add_log_processor(builder, processor)?;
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
            let exporter = crate::exporters::grafana_cloud::build_http_log_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "datadog-otlp")]
        LogExporter::DatadogOtlpHttp(config) => {
            let exporter = crate::exporters::datadog_otlp::build_http_log_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "datadog-otlp")]
        LogExporter::DatadogOtlpGrpc(config) => {
            let exporter = crate::exporters::datadog_otlp::build_grpc_log_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(not(feature = "otlp"))]
        LogExporter::OtlpHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::OtlpHttp,
            reason: "Enable the 'otlp' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "otlp"))]
        LogExporter::OtlpGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::OtlpGrpc,
            reason: "Enable the 'otlp' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "honeycomb"))]
        LogExporter::HoneycombHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::HoneycombHttp,
            reason: "Enable the 'honeycomb' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "honeycomb"))]
        LogExporter::HoneycombGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::HoneycombGrpc,
            reason: "Enable the 'honeycomb' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "new-relic"))]
        LogExporter::NewRelicHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::NewRelicHttp,
            reason: "Enable the 'new-relic' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "new-relic"))]
        LogExporter::NewRelicGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::NewRelicGrpc,
            reason: "Enable the 'new-relic' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "grafana-cloud"))]
        LogExporter::GrafanaCloud(_) => Err(InitError::Exporter {
            exporter: ExporterKind::GrafanaCloudHttp,
            reason: "Enable the 'grafana-cloud' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "datadog-otlp"))]
        LogExporter::DatadogOtlpHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpHttp,
            reason: "Enable the 'datadog-otlp' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "datadog-otlp"))]
        LogExporter::DatadogOtlpGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpGrpc,
            reason: "Enable the 'datadog-otlp' feature to use this exporter".to_string(),
        }),
        LogExporter::Console(_) => Err(InitError::Exporter {
            exporter: ExporterKind::Console,
            reason: "Console exporter is not supported for logs".to_string(),
        }),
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
            let exporter = crate::exporters::grafana_cloud::build_http_log_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "datadog-otlp")]
        LogExporter::DatadogOtlpHttp(config) => {
            let exporter = crate::exporters::datadog_otlp::build_http_log_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "datadog-otlp")]
        LogExporter::DatadogOtlpGrpc(config) => {
            let exporter = crate::exporters::datadog_otlp::build_grpc_log_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(not(feature = "otlp"))]
        LogExporter::OtlpHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::OtlpHttp,
            reason: "Enable the 'otlp' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "otlp"))]
        LogExporter::OtlpGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::OtlpGrpc,
            reason: "Enable the 'otlp' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "honeycomb"))]
        LogExporter::HoneycombHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::HoneycombHttp,
            reason: "Enable the 'honeycomb' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "honeycomb"))]
        LogExporter::HoneycombGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::HoneycombGrpc,
            reason: "Enable the 'honeycomb' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "new-relic"))]
        LogExporter::NewRelicHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::NewRelicHttp,
            reason: "Enable the 'new-relic' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "new-relic"))]
        LogExporter::NewRelicGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::NewRelicGrpc,
            reason: "Enable the 'new-relic' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "grafana-cloud"))]
        LogExporter::GrafanaCloud(_) => Err(InitError::Exporter {
            exporter: ExporterKind::GrafanaCloudHttp,
            reason: "Enable the 'grafana-cloud' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "datadog-otlp"))]
        LogExporter::DatadogOtlpHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpHttp,
            reason: "Enable the 'datadog-otlp' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "datadog-otlp"))]
        LogExporter::DatadogOtlpGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpGrpc,
            reason: "Enable the 'datadog-otlp' feature to use this exporter".to_string(),
        }),
        LogExporter::Console(_) => Err(InitError::Exporter {
            exporter: ExporterKind::Console,
            reason: "Console exporter is not supported for logs".to_string(),
        }),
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
