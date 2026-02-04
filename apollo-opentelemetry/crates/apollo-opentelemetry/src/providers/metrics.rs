//! Meter provider builder.
//!
//! See the [OpenTelemetry Metrics SDK specification](https://opentelemetry.io/docs/specs/otel/metrics/sdk/)
//! for details.

#[cfg(any(
    feature = "otlp",
    feature = "honeycomb",
    feature = "new-relic",
    feature = "grafana-cloud",
    feature = "datadog-otlp"
))]
use std::time::Duration;

use opentelemetry_sdk::Resource;
#[cfg(any(
    feature = "otlp",
    feature = "honeycomb",
    feature = "new-relic",
    feature = "grafana-cloud",
    feature = "datadog-otlp"
))]
use opentelemetry_sdk::metrics::PeriodicReader;
use opentelemetry_sdk::metrics::{MeterProviderBuilder, SdkMeterProvider};

use crate::InitError;
use crate::config::{MetricExporter, MetricReader, OpenTelemetryConfig};
use crate::error::ExporterKind;

/// Build a MeterProvider from configuration.
pub(crate) fn build_meter_provider(
    config: &OpenTelemetryConfig,
    mut builder: MeterProviderBuilder,
) -> Result<SdkMeterProvider, InitError> {
    // Set resource if configured
    let resource: Resource = (&config.resource).into();
    builder = builder.with_resource(resource);

    for reader_config in &config.meter_provider.readers {
        builder = add_metric_reader(builder, reader_config)?;
    }

    Ok(builder.build())
}

fn add_metric_reader(
    builder: MeterProviderBuilder,
    config: &MetricReader,
) -> Result<MeterProviderBuilder, InitError> {
    match config {
        MetricReader::Periodic(periodic_config) => {
            add_periodic_reader(builder, &periodic_config.exporter, periodic_config.interval)
        }
        MetricReader::Pull(pull_config) => {
            // Pull readers aren't directly supported, use periodic with low interval
            add_periodic_reader(builder, &pull_config.exporter, 1000)
        }
    }
}

fn add_periodic_reader(
    #[allow(unused_variables)] builder: MeterProviderBuilder,
    exporter_config: &MetricExporter,
    #[allow(unused_variables)] interval_ms: u64,
) -> Result<MeterProviderBuilder, InitError> {
    #[cfg(any(
        feature = "otlp",
        feature = "honeycomb",
        feature = "new-relic",
        feature = "grafana-cloud",
        feature = "datadog-otlp"
    ))]
    let interval = Duration::from_millis(interval_ms);

    match exporter_config {
        #[cfg(feature = "otlp")]
        MetricExporter::OtlpHttp(config) => {
            let exporter = crate::exporters::otlp::build_otlp_metric_exporter(config)?;
            let reader = PeriodicReader::builder(exporter)
                .with_interval(interval)
                .build();
            Ok(builder.with_reader(reader))
        }
        #[cfg(feature = "otlp")]
        MetricExporter::OtlpGrpc(config) => {
            let exporter = crate::exporters::otlp::build_otlp_grpc_metric_exporter(config)?;
            let reader = PeriodicReader::builder(exporter)
                .with_interval(interval)
                .build();
            Ok(builder.with_reader(reader))
        }
        #[cfg(feature = "honeycomb")]
        MetricExporter::HoneycombHttp(config) => {
            let exporter = crate::exporters::honeycomb::build_http_metric_exporter(config)?;
            let reader = PeriodicReader::builder(exporter)
                .with_interval(interval)
                .build();
            Ok(builder.with_reader(reader))
        }
        #[cfg(feature = "honeycomb")]
        MetricExporter::HoneycombGrpc(config) => {
            let exporter = crate::exporters::honeycomb::build_grpc_metric_exporter(config)?;
            let reader = PeriodicReader::builder(exporter)
                .with_interval(interval)
                .build();
            Ok(builder.with_reader(reader))
        }
        #[cfg(feature = "new-relic")]
        MetricExporter::NewRelicHttp(config) => {
            let exporter = crate::exporters::new_relic::build_http_metric_exporter(config)?;
            let reader = PeriodicReader::builder(exporter)
                .with_interval(interval)
                .build();
            Ok(builder.with_reader(reader))
        }
        #[cfg(feature = "new-relic")]
        MetricExporter::NewRelicGrpc(config) => {
            let exporter = crate::exporters::new_relic::build_grpc_metric_exporter(config)?;
            let reader = PeriodicReader::builder(exporter)
                .with_interval(interval)
                .build();
            Ok(builder.with_reader(reader))
        }
        #[cfg(feature = "grafana-cloud")]
        MetricExporter::GrafanaCloud(config) => {
            let exporter = crate::exporters::grafana_cloud::build_http_metric_exporter(config)?;
            let reader = PeriodicReader::builder(exporter)
                .with_interval(interval)
                .build();
            Ok(builder.with_reader(reader))
        }
        #[cfg(feature = "datadog-otlp")]
        MetricExporter::DatadogOtlpHttp(config) => {
            let exporter = crate::exporters::datadog_otlp::build_http_metric_exporter(config)?;
            let reader = PeriodicReader::builder(exporter)
                .with_interval(interval)
                .build();
            Ok(builder.with_reader(reader))
        }
        #[cfg(feature = "datadog-otlp")]
        MetricExporter::DatadogOtlpGrpc(config) => {
            let exporter = crate::exporters::datadog_otlp::build_grpc_metric_exporter(config)?;
            let reader = PeriodicReader::builder(exporter)
                .with_interval(interval)
                .build();
            Ok(builder.with_reader(reader))
        }
        #[cfg(not(feature = "otlp"))]
        MetricExporter::OtlpHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::OtlpHttp,
            reason: "Enable the 'otlp' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "otlp"))]
        MetricExporter::OtlpGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::OtlpGrpc,
            reason: "Enable the 'otlp' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "honeycomb"))]
        MetricExporter::HoneycombHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::HoneycombHttp,
            reason: "Enable the 'honeycomb' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "honeycomb"))]
        MetricExporter::HoneycombGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::HoneycombGrpc,
            reason: "Enable the 'honeycomb' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "new-relic"))]
        MetricExporter::NewRelicHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::NewRelicHttp,
            reason: "Enable the 'new-relic' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "new-relic"))]
        MetricExporter::NewRelicGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::NewRelicGrpc,
            reason: "Enable the 'new-relic' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "grafana-cloud"))]
        MetricExporter::GrafanaCloud(_) => Err(InitError::Exporter {
            exporter: ExporterKind::GrafanaCloudHttp,
            reason: "Enable the 'grafana-cloud' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "datadog-otlp"))]
        MetricExporter::DatadogOtlpHttp(_) => Err(InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpHttp,
            reason: "Enable the 'datadog-otlp' feature to use this exporter".to_string(),
        }),
        #[cfg(not(feature = "datadog-otlp"))]
        MetricExporter::DatadogOtlpGrpc(_) => Err(InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpGrpc,
            reason: "Enable the 'datadog-otlp' feature to use this exporter".to_string(),
        }),
        MetricExporter::Console(_) => Err(InitError::Exporter {
            exporter: ExporterKind::Console,
            reason: "Console exporter is not supported for metrics".to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;
    use opentelemetry_sdk::metrics::SdkMeterProvider;

    use super::*;

    #[test]
    fn build_meter_provider_with_otlp_http() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                meter_provider:
                  readers:
                    - periodic:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
                        interval: 60000
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkMeterProvider::builder();
        let result = build_meter_provider(&config, builder);
        assert!(result.is_ok());
    }

    #[test]
    fn build_meter_provider_with_resource() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                resource:
                  attributes:
                    - name: service.name
                      value: test-service
                meter_provider:
                  readers:
                    - periodic:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
                        interval: 60000
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkMeterProvider::builder();
        let result = build_meter_provider(&config, builder);
        assert!(result.is_ok());
    }

    #[test]
    fn build_meter_provider_with_pull_reader() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                meter_provider:
                  readers:
                    - pull:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkMeterProvider::builder();
        let result = build_meter_provider(&config, builder);
        assert!(result.is_ok());
    }
}
