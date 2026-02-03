//! Tracer provider builder.
//!
//! See the [OpenTelemetry Tracing SDK specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/)
//! for details.

use opentelemetry_sdk::Resource;
use opentelemetry_sdk::trace::{SdkTracerProvider, SpanLimits, TracerProviderBuilder};

use crate::InitError;
use crate::config::traces::SpanLimitsConfig;
use crate::config::{OpenTelemetryConfig, SpanExporter, SpanProcessor};

/// Build a TracerProvider from configuration.
pub(crate) fn build_tracer_provider(
    config: &OpenTelemetryConfig,
    mut builder: TracerProviderBuilder,
) -> Result<SdkTracerProvider, InitError> {
    // Set resource if configured
    if let Some(resource_config) = &config.resource {
        let resource: Resource = resource_config.into();
        builder = builder.with_resource(resource);
    }

    // Apply tracer-specific config if present
    if let Some(tracer_config) = &config.tracer_provider {
        // Set sampler if configured
        if let Some(sampler_config) = &tracer_config.sampler {
            let sampler = opentelemetry_sdk::trace::Sampler::from(sampler_config);
            builder = builder.with_sampler(sampler);
        }

        // Set span limits
        builder = builder.with_span_limits(SpanLimits::from(&tracer_config.limits));

        // Add processors from config
        for processor in &tracer_config.processors {
            builder = add_span_processor(builder, processor)?;
        }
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
            let exporter = crate::exporters::grafana_cloud::build_span_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlp(config) => {
            let exporter = crate::exporters::datadog_otlp::build_span_exporter(config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        _ => Err(exporter_not_enabled(exporter_config)),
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
            let exporter = crate::exporters::grafana_cloud::build_span_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlp(config) => {
            let exporter = crate::exporters::datadog_otlp::build_span_exporter(config)?;
            Ok(builder.with_batch_exporter(exporter))
        }
        _ => Err(exporter_not_enabled(exporter_config)),
    }
}

fn exporter_not_enabled(exporter: &SpanExporter) -> InitError {
    let (name, feature) = match exporter {
        SpanExporter::OtlpHttp(_) | SpanExporter::OtlpGrpc(_) => ("OTLP", "otlp"),
        SpanExporter::Datadog(_) => ("Datadog (native)", "datadog"),
        SpanExporter::DatadogOtlp(_) => ("Datadog OTLP", "datadog-otlp"),
        SpanExporter::NewRelicHttp(_) | SpanExporter::NewRelicGrpc(_) => ("New Relic", "new-relic"),
        SpanExporter::HoneycombHttp(_) | SpanExporter::HoneycombGrpc(_) => {
            ("Honeycomb", "honeycomb")
        }
        SpanExporter::GrafanaCloud(_) => ("Grafana Cloud", "grafana-cloud"),
        SpanExporter::Console(_) => ("Console", "console"),
    };
    InitError::Exporter {
        exporter: name.to_string(),
        reason: format!("Enable the '{feature}' feature to use this exporter"),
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

        let limits_config = &config.tracer_provider.unwrap().limits;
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

        let limits_config = &config.tracer_provider.unwrap().limits;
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
