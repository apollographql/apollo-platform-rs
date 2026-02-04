//! Tracer provider builder.
//!
//! See the [OpenTelemetry Tracing SDK specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/)
//! for details.

use opentelemetry_sdk::Resource;
use opentelemetry_sdk::trace::{SdkTracerProvider, SpanLimits, TracerProviderBuilder};

use crate::InitError;
use crate::config::traces::SpanLimitsConfig;
use crate::config::{OpenTelemetryConfig, SpanExporter, SpanProcessor};
use crate::error::ExporterKind;

/// Build a TracerProvider from configuration.
pub(crate) fn build_tracer_provider(
    config: &OpenTelemetryConfig,
    mut builder: TracerProviderBuilder,
) -> Result<SdkTracerProvider, InitError> {
    // Set resource if configured
    let resource: Resource = (&config.resource).into();
    builder = builder.with_resource(resource);

    // Set sampler if configured
    let sampler = opentelemetry_sdk::trace::Sampler::from(&config.tracer_provider.sampler);
    builder = builder.with_sampler(sampler);

    // Set span limits
    builder = builder.with_span_limits(SpanLimits::from(&config.tracer_provider.limits));

    // Add processors from config
    for processor in &config.tracer_provider.processors {
        builder = add_span_processor(builder, processor)?;
    }

    Ok(builder.build())
}

/// Convert span limits config to SDK span limits.
impl From<&SpanLimitsConfig> for SpanLimits {
    fn from(config: &SpanLimitsConfig) -> Self {
        SpanLimits {
            max_attributes_per_span: config.attribute_count_limit,
            max_events_per_span: config.event_count_limit,
            max_links_per_span: config.link_count_limit,
            max_attributes_per_event: config.event_attribute_count_limit,
            max_attributes_per_link: config.link_attribute_count_limit,
        }
    }
}

fn add_span_processor(
    builder: TracerProviderBuilder,
    config: &SpanProcessor,
) -> Result<TracerProviderBuilder, InitError> {
    match config {
        SpanProcessor::Batch(batch_config) => {
            add_batch_span_processor(builder, &batch_config.exporter)
        }
        SpanProcessor::Simple(simple_config) => {
            add_simple_span_processor(builder, &simple_config.exporter)
        }
    }
}

fn add_simple_span_processor(
    #[allow(unused_variables)] builder: TracerProviderBuilder,
    exporter_config: &SpanExporter,
) -> Result<TracerProviderBuilder, InitError> {
    match exporter_config {
        #[cfg(feature = "otlp")]
        SpanExporter::OtlpHttp(config) => {
            let exporter = crate::exporters::otlp::build_otlp_span_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "otlp")]
        SpanExporter::OtlpGrpc(config) => {
            let exporter = crate::exporters::otlp::build_otlp_grpc_span_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "honeycomb")]
        SpanExporter::HoneycombHttp(config) => {
            let exporter = crate::exporters::honeycomb::build_http_span_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "honeycomb")]
        SpanExporter::HoneycombGrpc(config) => {
            let exporter = crate::exporters::honeycomb::build_grpc_span_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "new-relic")]
        SpanExporter::NewRelicHttp(config) => {
            let exporter = crate::exporters::new_relic::build_http_span_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "new-relic")]
        SpanExporter::NewRelicGrpc(config) => {
            let exporter = crate::exporters::new_relic::build_grpc_span_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "grafana-cloud")]
        SpanExporter::GrafanaCloud(config) => {
            let exporter = crate::exporters::grafana_cloud::build_http_span_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlpHttp(config) => {
            let exporter = crate::exporters::datadog_otlp::build_http_span_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlpGrpc(config) => {
            let exporter = crate::exporters::datadog_otlp::build_grpc_span_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(not(feature = "otlp"))]
        SpanExporter::OtlpHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::OtlpHttp,
            reason: "Enable the 'otlp' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "otlp"))]
        SpanExporter::OtlpGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::OtlpGrpc,
            reason: "Enable the 'otlp' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "honeycomb"))]
        SpanExporter::HoneycombHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::HoneycombHttp,
            reason: "Enable the 'honeycomb' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "honeycomb"))]
        SpanExporter::HoneycombGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::HoneycombGrpc,
            reason: "Enable the 'honeycomb' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "new-relic"))]
        SpanExporter::NewRelicHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::NewRelicHttp,
            reason: "Enable the 'new-relic' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "new-relic"))]
        SpanExporter::NewRelicGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::NewRelicGrpc,
            reason: "Enable the 'new-relic' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "grafana-cloud"))]
        SpanExporter::GrafanaCloud(_) => Err(InitError::Exporter {
            exporter: ExporterKind::GrafanaCloudHttp,
            reason: "Enable the 'grafana-cloud' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "datadog-otlp"))]
        SpanExporter::DatadogOtlpHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpHttp,
            reason: "Enable the 'datadog-otlp' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "datadog-otlp"))]
        SpanExporter::DatadogOtlpGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpGrpc,
            reason: "Enable the 'datadog-otlp' feature to use this exporter".to_string(),
        }),
        SpanExporter::Datadog(_) => Err(InitError::Exporter {
            exporter: ExporterKind::Datadog,
            reason: "Datadog native exporter is not yet implemented".to_string(),
        }),
        SpanExporter::Console(_) => Err(InitError::Exporter {
            exporter: ExporterKind::Console,
            reason: "Console exporter is not supported for traces".to_string(),
        }),
    }
}

fn add_batch_span_processor(
    #[allow(unused_variables)] builder: TracerProviderBuilder,
    exporter_config: &SpanExporter,
) -> Result<TracerProviderBuilder, InitError> {
    match exporter_config {
        #[cfg(feature = "otlp")]
        SpanExporter::OtlpHttp(config) => {
            let exporter = crate::exporters::otlp::build_otlp_span_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "otlp")]
        SpanExporter::OtlpGrpc(config) => {
            let exporter = crate::exporters::otlp::build_otlp_grpc_span_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "honeycomb")]
        SpanExporter::HoneycombHttp(config) => {
            let exporter = crate::exporters::honeycomb::build_http_span_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "honeycomb")]
        SpanExporter::HoneycombGrpc(config) => {
            let exporter = crate::exporters::honeycomb::build_grpc_span_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "new-relic")]
        SpanExporter::NewRelicHttp(config) => {
            let exporter = crate::exporters::new_relic::build_http_span_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "new-relic")]
        SpanExporter::NewRelicGrpc(config) => {
            let exporter = crate::exporters::new_relic::build_grpc_span_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "grafana-cloud")]
        SpanExporter::GrafanaCloud(config) => {
            let exporter = crate::exporters::grafana_cloud::build_http_span_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlpHttp(config) => {
            let exporter = crate::exporters::datadog_otlp::build_http_span_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlpGrpc(config) => {
            let exporter = crate::exporters::datadog_otlp::build_grpc_span_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(not(feature = "otlp"))]
        SpanExporter::OtlpHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::OtlpHttp,
            reason: "Enable the 'otlp' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "otlp"))]
        SpanExporter::OtlpGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::OtlpGrpc,
            reason: "Enable the 'otlp' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "honeycomb"))]
        SpanExporter::HoneycombHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::HoneycombHttp,
            reason: "Enable the 'honeycomb' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "honeycomb"))]
        SpanExporter::HoneycombGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::HoneycombGrpc,
            reason: "Enable the 'honeycomb' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "new-relic"))]
        SpanExporter::NewRelicHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::NewRelicHttp,
            reason: "Enable the 'new-relic' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "new-relic"))]
        SpanExporter::NewRelicGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::NewRelicGrpc,
            reason: "Enable the 'new-relic' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "grafana-cloud"))]
        SpanExporter::GrafanaCloud(_) => Err(InitError::Exporter {
            exporter: ExporterKind::GrafanaCloudHttp,
            reason: "Enable the 'grafana-cloud' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "datadog-otlp"))]
        SpanExporter::DatadogOtlpHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpHttp,
            reason: "Enable the 'datadog-otlp' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "datadog-otlp"))]
        SpanExporter::DatadogOtlpGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpGrpc,
            reason: "Enable the 'datadog-otlp' feature to use this exporter".to_string(),
        }),
        SpanExporter::Datadog(_) => Err(InitError::Exporter {
            exporter: ExporterKind::Datadog,
            reason: "Datadog native exporter is not yet implemented".to_string(),
        }),
        SpanExporter::Console(_) => Err(InitError::Exporter {
            exporter: ExporterKind::Console,
            reason: "Console exporter is not supported for traces".to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;
    use opentelemetry_sdk::trace::SdkTracerProvider;

    use super::*;

    #[test]
    fn span_limits_conversion() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  limits:
                    attribute_count_limit: 64
                    event_count_limit: 256
                    link_count_limit: 32
                    event_attribute_count_limit: 16
                    link_attribute_count_limit: 8
            "},
            &Default::default(),
        )
        .unwrap();

        let limits_config = &config.tracer_provider.limits;
        let limits: SpanLimits = limits_config.into();

        assert_eq!(limits.max_attributes_per_span, 64);
        assert_eq!(limits.max_events_per_span, 256);
        assert_eq!(limits.max_links_per_span, 32);
        assert_eq!(limits.max_attributes_per_event, 16);
        assert_eq!(limits.max_attributes_per_link, 8);
    }

    #[test]
    fn span_limits_default_values() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors: []
            "},
            &Default::default(),
        )
        .unwrap();

        let limits_config = &config.tracer_provider.limits;
        let limits: SpanLimits = limits_config.into();

        assert_eq!(limits.max_attributes_per_span, 128);
        assert_eq!(limits.max_events_per_span, 128);
        assert_eq!(limits.max_links_per_span, 128);
        assert_eq!(limits.max_attributes_per_event, 128);
        assert_eq!(limits.max_attributes_per_link, 128);
    }

    #[test]
    fn build_tracer_provider_with_otlp_http() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkTracerProvider::builder();
        let result = build_tracer_provider(&config, builder);
        assert!(result.is_ok());
    }

    #[test]
    fn build_tracer_provider_with_resource() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                resource:
                  attributes:
                    - name: service.name
                      value: test-service
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkTracerProvider::builder();
        let result = build_tracer_provider(&config, builder);
        assert!(result.is_ok());
    }

    #[test]
    fn build_tracer_provider_with_sampler() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  sampler:
                    trace_id_ratio_based:
                      ratio: 0.5
                  processors:
                    - batch:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkTracerProvider::builder();
        let result = build_tracer_provider(&config, builder);
        assert!(result.is_ok());
    }
}
