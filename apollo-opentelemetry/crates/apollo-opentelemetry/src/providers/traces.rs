//! Trace provider building from configuration.

use opentelemetry_sdk::Resource;
use opentelemetry_sdk::trace::{Sampler, SdkTracerProvider};

use crate::config::{
    OpenTelemetryConfig, OtlpGrpcExporterConfig, OtlpHttpExporterConfig, Protocol,
    SpanExporterConfig, SpanProcessorConfig,
};
use crate::error::InitError;

/// Build a TracerProvider from configuration.
pub fn build_tracer_provider(config: &OpenTelemetryConfig) -> Result<SdkTracerProvider, InitError> {
    let resource: Resource = (&config.resource).into();
    let sampler: Sampler = (&config.tracer_provider.sampler).into();

    let mut builder = SdkTracerProvider::builder()
        .with_resource(resource)
        .with_sampler(sampler);

    for processor_config in &config.tracer_provider.processors {
        builder = add_span_processor(builder, processor_config)?;
    }

    Ok(builder.build())
}

fn add_span_processor(
    builder: opentelemetry_sdk::trace::TracerProviderBuilder,
    config: &SpanProcessorConfig,
) -> Result<opentelemetry_sdk::trace::TracerProviderBuilder, InitError> {
    match config {
        SpanProcessorConfig::Batch(batch_config) => {
            add_batch_processor(builder, &batch_config.exporter, batch_config)
        }
        SpanProcessorConfig::Simple(simple_config) => {
            add_simple_processor(builder, &simple_config.exporter)
        }
        SpanProcessorConfig::RateLimited(rate_limited_config) => {
            add_rate_limited_processor(builder, &rate_limited_config.exporter, rate_limited_config)
        }
    }
}

fn add_simple_processor(
    builder: opentelemetry_sdk::trace::TracerProviderBuilder,
    exporter_config: &SpanExporterConfig,
) -> Result<opentelemetry_sdk::trace::TracerProviderBuilder, InitError> {
    match exporter_config {
        SpanExporterConfig::Console(_) => {
            Ok(builder.with_simple_exporter(opentelemetry_stdout::SpanExporter::default()))
        }
        SpanExporterConfig::OtlpHttp(otlp_config) => {
            let exporter = build_otlp_http_span_exporter(otlp_config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "otlp")]
        SpanExporterConfig::OtlpGrpc(grpc_config) => {
            let exporter = crate::exporters::build_otlp_grpc_span_exporter(grpc_config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "datadog")]
        SpanExporterConfig::DatadogNative(dd_config) => {
            let exporter = crate::exporters::build_datadog_span_exporter(dd_config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "datadog")]
        SpanExporterConfig::DatadogOtlp(dd_config) => {
            build_vendor_span_exporter_simple(builder, dd_config.protocol, dd_config)
        }
        #[cfg(feature = "grafana")]
        SpanExporterConfig::Grafana(grafana_config) => {
            build_vendor_span_exporter_simple(builder, grafana_config.protocol, grafana_config)
        }
        #[cfg(feature = "honeycomb")]
        SpanExporterConfig::Honeycomb(honeycomb_config) => {
            build_vendor_span_exporter_simple(builder, honeycomb_config.protocol, honeycomb_config)
        }
        #[cfg(feature = "newrelic")]
        SpanExporterConfig::Newrelic(nr_config) => {
            build_vendor_span_exporter_simple(builder, nr_config.protocol, nr_config)
        }
        #[cfg(feature = "aws")]
        SpanExporterConfig::Aws(aws_config) => {
            let otlp_config: OtlpHttpExporterConfig = aws_config.into();
            let exporter = build_otlp_http_span_exporter(&otlp_config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "gcp")]
        SpanExporterConfig::Gcp(gcp_config) => {
            let otlp_config: crate::config::OtlpGrpcExporterConfig = gcp_config.into();
            let exporter = crate::exporters::build_otlp_grpc_span_exporter(&otlp_config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
    }
}

fn add_batch_processor(
    builder: opentelemetry_sdk::trace::TracerProviderBuilder,
    exporter_config: &SpanExporterConfig,
    batch_config: &crate::config::BatchSpanProcessorConfig,
) -> Result<opentelemetry_sdk::trace::TracerProviderBuilder, InitError> {
    use crate::processors::trace::build_batch_span_processor;

    match exporter_config {
        SpanExporterConfig::Console(_) => {
            let exporter = opentelemetry_stdout::SpanExporter::default();
            let processor = build_batch_span_processor(exporter, batch_config);
            Ok(builder.with_span_processor(processor))
        }
        SpanExporterConfig::OtlpHttp(otlp_config) => {
            let exporter = build_otlp_http_span_exporter(otlp_config)?;
            let processor = build_batch_span_processor(exporter, batch_config);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "otlp")]
        SpanExporterConfig::OtlpGrpc(grpc_config) => {
            let exporter = crate::exporters::build_otlp_grpc_span_exporter(grpc_config)?;
            let processor = build_batch_span_processor(exporter, batch_config);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "datadog")]
        SpanExporterConfig::DatadogNative(dd_config) => {
            let exporter = crate::exporters::build_datadog_span_exporter(dd_config)?;
            let processor = build_batch_span_processor(exporter, batch_config);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "datadog")]
        SpanExporterConfig::DatadogOtlp(dd_config) => {
            build_vendor_span_exporter_batch(builder, dd_config.protocol, dd_config, batch_config)
        }
        #[cfg(feature = "grafana")]
        SpanExporterConfig::Grafana(grafana_config) => build_vendor_span_exporter_batch(
            builder,
            grafana_config.protocol,
            grafana_config,
            batch_config,
        ),
        #[cfg(feature = "honeycomb")]
        SpanExporterConfig::Honeycomb(honeycomb_config) => build_vendor_span_exporter_batch(
            builder,
            honeycomb_config.protocol,
            honeycomb_config,
            batch_config,
        ),
        #[cfg(feature = "newrelic")]
        SpanExporterConfig::Newrelic(nr_config) => {
            build_vendor_span_exporter_batch(builder, nr_config.protocol, nr_config, batch_config)
        }
        #[cfg(feature = "aws")]
        SpanExporterConfig::Aws(aws_config) => {
            let otlp_config: OtlpHttpExporterConfig = aws_config.into();
            let exporter = build_otlp_http_span_exporter(&otlp_config)?;
            let processor = build_batch_span_processor(exporter, batch_config);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "gcp")]
        SpanExporterConfig::Gcp(gcp_config) => {
            let otlp_config: OtlpGrpcExporterConfig = gcp_config.into();
            let exporter = crate::exporters::build_otlp_grpc_span_exporter(&otlp_config)?;
            let processor = build_batch_span_processor(exporter, batch_config);
            Ok(builder.with_span_processor(processor))
        }
    }
}

fn add_rate_limited_processor(
    builder: opentelemetry_sdk::trace::TracerProviderBuilder,
    exporter_config: &SpanExporterConfig,
    rate_limited_config: &crate::config::RateLimitedSpanProcessorConfig,
) -> Result<opentelemetry_sdk::trace::TracerProviderBuilder, InitError> {
    use crate::processors::trace::build_rate_limited_span_processor;

    match exporter_config {
        SpanExporterConfig::Console(_) => {
            let exporter = opentelemetry_stdout::SpanExporter::default();
            let processor = build_rate_limited_span_processor(exporter, rate_limited_config);
            Ok(builder.with_span_processor(processor))
        }
        SpanExporterConfig::OtlpHttp(otlp_config) => {
            let exporter = build_otlp_http_span_exporter(otlp_config)?;
            let processor = build_rate_limited_span_processor(exporter, rate_limited_config);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "otlp")]
        SpanExporterConfig::OtlpGrpc(grpc_config) => {
            let exporter = crate::exporters::build_otlp_grpc_span_exporter(grpc_config)?;
            let processor = build_rate_limited_span_processor(exporter, rate_limited_config);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "datadog")]
        SpanExporterConfig::DatadogNative(dd_config) => {
            let exporter = crate::exporters::build_datadog_span_exporter(dd_config)?;
            let processor = build_rate_limited_span_processor(exporter, rate_limited_config);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "datadog")]
        SpanExporterConfig::DatadogOtlp(dd_config) => build_vendor_span_exporter_rate_limited(
            builder,
            dd_config.protocol,
            dd_config,
            rate_limited_config,
        ),
        #[cfg(feature = "grafana")]
        SpanExporterConfig::Grafana(grafana_config) => build_vendor_span_exporter_rate_limited(
            builder,
            grafana_config.protocol,
            grafana_config,
            rate_limited_config,
        ),
        #[cfg(feature = "honeycomb")]
        SpanExporterConfig::Honeycomb(honeycomb_config) => build_vendor_span_exporter_rate_limited(
            builder,
            honeycomb_config.protocol,
            honeycomb_config,
            rate_limited_config,
        ),
        #[cfg(feature = "newrelic")]
        SpanExporterConfig::Newrelic(nr_config) => build_vendor_span_exporter_rate_limited(
            builder,
            nr_config.protocol,
            nr_config,
            rate_limited_config,
        ),
        #[cfg(feature = "aws")]
        SpanExporterConfig::Aws(aws_config) => {
            let otlp_config: OtlpHttpExporterConfig = aws_config.into();
            let exporter = build_otlp_http_span_exporter(&otlp_config)?;
            let processor = build_rate_limited_span_processor(exporter, rate_limited_config);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "gcp")]
        SpanExporterConfig::Gcp(gcp_config) => {
            let otlp_config: OtlpGrpcExporterConfig = gcp_config.into();
            let exporter = crate::exporters::build_otlp_grpc_span_exporter(&otlp_config)?;
            let processor = build_rate_limited_span_processor(exporter, rate_limited_config);
            Ok(builder.with_span_processor(processor))
        }
    }
}

#[cfg(feature = "otlp")]
fn build_otlp_http_span_exporter(
    config: &OtlpHttpExporterConfig,
) -> Result<opentelemetry_otlp::SpanExporter, InitError> {
    crate::exporters::build_otlp_span_exporter(config)
}

#[cfg(not(feature = "otlp"))]
fn build_otlp_http_span_exporter(
    _config: &OtlpHttpExporterConfig,
) -> Result<opentelemetry_stdout::SpanExporter, InitError> {
    Err(InitError::Exporter {
        exporter: "otlp_http".to_string(),
        reason: "OTLP exporter requires the 'otlp' feature".to_string(),
    })
}

/// Build a vendor span exporter with simple processor, respecting protocol choice.
#[cfg(feature = "otlp")]
fn build_vendor_span_exporter_simple<T>(
    builder: opentelemetry_sdk::trace::TracerProviderBuilder,
    protocol: Protocol,
    config: &T,
) -> Result<opentelemetry_sdk::trace::TracerProviderBuilder, InitError>
where
    for<'a> &'a T: Into<OtlpHttpExporterConfig> + Into<OtlpGrpcExporterConfig>,
{
    match protocol {
        Protocol::Http => {
            let otlp_config: OtlpHttpExporterConfig = config.into();
            let exporter = build_otlp_http_span_exporter(&otlp_config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        Protocol::Grpc => {
            let otlp_config: OtlpGrpcExporterConfig = config.into();
            let exporter = crate::exporters::build_otlp_grpc_span_exporter(&otlp_config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
    }
}

#[cfg(not(feature = "otlp"))]
fn build_vendor_span_exporter_simple<T>(
    _builder: opentelemetry_sdk::trace::TracerProviderBuilder,
    _protocol: Protocol,
    _config: &T,
) -> Result<opentelemetry_sdk::trace::TracerProviderBuilder, InitError>
where
    for<'a> &'a T: Into<OtlpHttpExporterConfig> + Into<OtlpGrpcExporterConfig>,
{
    Err(InitError::Exporter {
        exporter: "otlp".to_string(),
        reason: "OTLP exporter requires the 'otlp' feature".to_string(),
    })
}

/// Build a vendor span exporter with batch processor, respecting protocol choice.
#[cfg(feature = "otlp")]
fn build_vendor_span_exporter_batch<T>(
    builder: opentelemetry_sdk::trace::TracerProviderBuilder,
    protocol: Protocol,
    config: &T,
    batch_config: &crate::config::BatchSpanProcessorConfig,
) -> Result<opentelemetry_sdk::trace::TracerProviderBuilder, InitError>
where
    for<'a> &'a T: Into<OtlpHttpExporterConfig> + Into<OtlpGrpcExporterConfig>,
{
    use crate::processors::trace::build_batch_span_processor;

    match protocol {
        Protocol::Http => {
            let otlp_config: OtlpHttpExporterConfig = config.into();
            let exporter = build_otlp_http_span_exporter(&otlp_config)?;
            let processor = build_batch_span_processor(exporter, batch_config);
            Ok(builder.with_span_processor(processor))
        }
        Protocol::Grpc => {
            let otlp_config: OtlpGrpcExporterConfig = config.into();
            let exporter = crate::exporters::build_otlp_grpc_span_exporter(&otlp_config)?;
            let processor = build_batch_span_processor(exporter, batch_config);
            Ok(builder.with_span_processor(processor))
        }
    }
}

#[cfg(not(feature = "otlp"))]
fn build_vendor_span_exporter_batch<T>(
    _builder: opentelemetry_sdk::trace::TracerProviderBuilder,
    _protocol: Protocol,
    _config: &T,
    _batch_config: &crate::config::BatchSpanProcessorConfig,
) -> Result<opentelemetry_sdk::trace::TracerProviderBuilder, InitError>
where
    for<'a> &'a T: Into<OtlpHttpExporterConfig> + Into<OtlpGrpcExporterConfig>,
{
    Err(InitError::Exporter {
        exporter: "otlp".to_string(),
        reason: "OTLP exporter requires the 'otlp' feature".to_string(),
    })
}

/// Build a vendor span exporter with rate-limited processor, respecting protocol choice.
#[cfg(feature = "otlp")]
fn build_vendor_span_exporter_rate_limited<T>(
    builder: opentelemetry_sdk::trace::TracerProviderBuilder,
    protocol: Protocol,
    config: &T,
    rate_limited_config: &crate::config::RateLimitedSpanProcessorConfig,
) -> Result<opentelemetry_sdk::trace::TracerProviderBuilder, InitError>
where
    for<'a> &'a T: Into<OtlpHttpExporterConfig> + Into<OtlpGrpcExporterConfig>,
{
    use crate::processors::trace::build_rate_limited_span_processor;

    match protocol {
        Protocol::Http => {
            let otlp_config: OtlpHttpExporterConfig = config.into();
            let exporter = build_otlp_http_span_exporter(&otlp_config)?;
            let processor = build_rate_limited_span_processor(exporter, rate_limited_config);
            Ok(builder.with_span_processor(processor))
        }
        Protocol::Grpc => {
            let otlp_config: OtlpGrpcExporterConfig = config.into();
            let exporter = crate::exporters::build_otlp_grpc_span_exporter(&otlp_config)?;
            let processor = build_rate_limited_span_processor(exporter, rate_limited_config);
            Ok(builder.with_span_processor(processor))
        }
    }
}

#[cfg(not(feature = "otlp"))]
fn build_vendor_span_exporter_rate_limited<T>(
    _builder: opentelemetry_sdk::trace::TracerProviderBuilder,
    _protocol: Protocol,
    _config: &T,
    _rate_limited_config: &crate::config::RateLimitedSpanProcessorConfig,
) -> Result<opentelemetry_sdk::trace::TracerProviderBuilder, InitError>
where
    for<'a> &'a T: Into<OtlpHttpExporterConfig> + Into<OtlpGrpcExporterConfig>,
{
    Err(InitError::Exporter {
        exporter: "otlp".to_string(),
        reason: "OTLP exporter requires the 'otlp' feature".to_string(),
    })
}
