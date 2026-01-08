//! Metrics provider building from configuration.

use std::time::Duration;

use opentelemetry_sdk::Resource;
use opentelemetry_sdk::metrics::{PeriodicReader, SdkMeterProvider};

use crate::config::{
    MetricExporterConfig, MetricReaderConfig, OpenTelemetryConfig, OtlpGrpcExporterConfig,
    OtlpHttpExporterConfig, Protocol,
};
use crate::error::InitError;

/// Build a MeterProvider from configuration.
pub fn build_meter_provider(config: &OpenTelemetryConfig) -> Result<SdkMeterProvider, InitError> {
    let resource: Resource = (&config.resource).into();
    let mut builder = SdkMeterProvider::builder().with_resource(resource);

    for reader_config in &config.meter_provider.readers {
        builder = add_metric_reader(builder, reader_config)?;
    }

    Ok(builder.build())
}

fn add_metric_reader(
    builder: opentelemetry_sdk::metrics::MeterProviderBuilder,
    config: &MetricReaderConfig,
) -> Result<opentelemetry_sdk::metrics::MeterProviderBuilder, InitError> {
    match config {
        MetricReaderConfig::Periodic(periodic_config) => {
            add_periodic_reader(builder, &periodic_config.exporter, periodic_config.interval)
        }
    }
}

fn add_periodic_reader(
    builder: opentelemetry_sdk::metrics::MeterProviderBuilder,
    exporter_config: &MetricExporterConfig,
    interval_ms: u64,
) -> Result<opentelemetry_sdk::metrics::MeterProviderBuilder, InitError> {
    match exporter_config {
        MetricExporterConfig::Console(_) => {
            let exporter = opentelemetry_stdout::MetricExporter::default();
            let reader = PeriodicReader::builder(exporter)
                .with_interval(Duration::from_millis(interval_ms))
                .build();
            Ok(builder.with_reader(reader))
        }
        MetricExporterConfig::OtlpHttp(otlp_config) => {
            let exporter = build_otlp_http_metric_exporter(otlp_config)?;
            let reader = PeriodicReader::builder(exporter)
                .with_interval(Duration::from_millis(interval_ms))
                .build();
            Ok(builder.with_reader(reader))
        }
        #[cfg(feature = "otlp")]
        MetricExporterConfig::OtlpGrpc(grpc_config) => {
            let exporter = crate::exporters::build_otlp_grpc_metric_exporter(grpc_config)?;
            let reader = PeriodicReader::builder(exporter)
                .with_interval(Duration::from_millis(interval_ms))
                .build();
            Ok(builder.with_reader(reader))
        }
        #[cfg(feature = "datadog")]
        MetricExporterConfig::DatadogNative(_) => Err(InitError::Exporter {
            exporter: "datadog_native".to_string(),
            reason: "Datadog native metrics exporter not yet implemented".to_string(),
        }),
        #[cfg(feature = "datadog")]
        MetricExporterConfig::DatadogOtlp(dd_config) => {
            build_vendor_metric_exporter(builder, dd_config.protocol, dd_config, interval_ms)
        }
        #[cfg(feature = "grafana")]
        MetricExporterConfig::Grafana(grafana_config) => build_vendor_metric_exporter(
            builder,
            grafana_config.protocol,
            grafana_config,
            interval_ms,
        ),
        #[cfg(feature = "honeycomb")]
        MetricExporterConfig::Honeycomb(honeycomb_config) => build_vendor_metric_exporter(
            builder,
            honeycomb_config.protocol,
            honeycomb_config,
            interval_ms,
        ),
        #[cfg(feature = "newrelic")]
        MetricExporterConfig::Newrelic(nr_config) => {
            build_vendor_metric_exporter(builder, nr_config.protocol, nr_config, interval_ms)
        }
    }
}

#[cfg(feature = "otlp")]
fn build_otlp_http_metric_exporter(
    config: &OtlpHttpExporterConfig,
) -> Result<opentelemetry_otlp::MetricExporter, InitError> {
    crate::exporters::build_otlp_metric_exporter(config)
}

#[cfg(not(feature = "otlp"))]
fn build_otlp_http_metric_exporter(
    _config: &OtlpHttpExporterConfig,
) -> Result<opentelemetry_stdout::MetricExporter, InitError> {
    Err(InitError::Exporter {
        exporter: "otlp_http".to_string(),
        reason: "OTLP exporter requires the 'otlp' feature".to_string(),
    })
}

/// Build a vendor metric exporter with periodic reader, respecting protocol choice.
#[cfg(feature = "otlp")]
fn build_vendor_metric_exporter<T>(
    builder: opentelemetry_sdk::metrics::MeterProviderBuilder,
    protocol: Protocol,
    config: &T,
    interval_ms: u64,
) -> Result<opentelemetry_sdk::metrics::MeterProviderBuilder, InitError>
where
    for<'a> &'a T: Into<OtlpHttpExporterConfig> + Into<OtlpGrpcExporterConfig>,
{
    match protocol {
        Protocol::Http => {
            let otlp_config: OtlpHttpExporterConfig = config.into();
            let exporter = build_otlp_http_metric_exporter(&otlp_config)?;
            let reader = PeriodicReader::builder(exporter)
                .with_interval(Duration::from_millis(interval_ms))
                .build();
            Ok(builder.with_reader(reader))
        }
        Protocol::Grpc => {
            let otlp_config: OtlpGrpcExporterConfig = config.into();
            let exporter = crate::exporters::build_otlp_grpc_metric_exporter(&otlp_config)?;
            let reader = PeriodicReader::builder(exporter)
                .with_interval(Duration::from_millis(interval_ms))
                .build();
            Ok(builder.with_reader(reader))
        }
    }
}

#[cfg(not(feature = "otlp"))]
fn build_vendor_metric_exporter<T>(
    _builder: opentelemetry_sdk::metrics::MeterProviderBuilder,
    _protocol: Protocol,
    _config: &T,
    _interval_ms: u64,
) -> Result<opentelemetry_sdk::metrics::MeterProviderBuilder, InitError>
where
    for<'a> &'a T: Into<OtlpHttpExporterConfig> + Into<OtlpGrpcExporterConfig>,
{
    Err(InitError::Exporter {
        exporter: "otlp".to_string(),
        reason: "OTLP exporter requires the 'otlp' feature".to_string(),
    })
}
