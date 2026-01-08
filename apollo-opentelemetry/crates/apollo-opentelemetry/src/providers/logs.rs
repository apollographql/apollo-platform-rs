//! Logger provider building from configuration.

use opentelemetry_sdk::Resource;
use opentelemetry_sdk::logs::SdkLoggerProvider;

use crate::config::{
    LogExporterConfig, LogProcessorConfig, OpenTelemetryConfig, OtlpGrpcExporterConfig,
    OtlpHttpExporterConfig, Protocol,
};
use crate::error::InitError;

/// Build a LoggerProvider from configuration.
pub fn build_logger_provider(config: &OpenTelemetryConfig) -> Result<SdkLoggerProvider, InitError> {
    let resource: Resource = (&config.resource).into();
    let mut builder = SdkLoggerProvider::builder().with_resource(resource);

    for processor_config in &config.logger_provider.processors {
        builder = add_log_processor(builder, processor_config)?;
    }

    Ok(builder.build())
}

fn add_log_processor(
    builder: opentelemetry_sdk::logs::LoggerProviderBuilder,
    config: &LogProcessorConfig,
) -> Result<opentelemetry_sdk::logs::LoggerProviderBuilder, InitError> {
    match config {
        LogProcessorConfig::Batch(batch_config) => {
            add_batch_processor(builder, &batch_config.exporter, batch_config)
        }
        LogProcessorConfig::Simple(simple_config) => {
            add_simple_processor(builder, &simple_config.exporter)
        }
        LogProcessorConfig::RateLimited(rate_limited_config) => {
            add_rate_limited_processor(builder, &rate_limited_config.exporter, rate_limited_config)
        }
    }
}

fn add_simple_processor(
    builder: opentelemetry_sdk::logs::LoggerProviderBuilder,
    exporter_config: &LogExporterConfig,
) -> Result<opentelemetry_sdk::logs::LoggerProviderBuilder, InitError> {
    match exporter_config {
        LogExporterConfig::Console(_) => {
            Ok(builder.with_simple_exporter(opentelemetry_stdout::LogExporter::default()))
        }
        LogExporterConfig::OtlpHttp(otlp_config) => {
            let exporter = build_otlp_http_log_exporter(otlp_config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "otlp")]
        LogExporterConfig::OtlpGrpc(grpc_config) => {
            let exporter = crate::exporters::build_otlp_grpc_log_exporter(grpc_config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        #[cfg(feature = "datadog")]
        LogExporterConfig::DatadogNative(_) => Err(InitError::Exporter {
            exporter: "datadog_native".to_string(),
            reason: "Datadog native log exporter not yet implemented".to_string(),
        }),
        #[cfg(feature = "datadog")]
        LogExporterConfig::DatadogOtlp(dd_config) => {
            build_vendor_log_exporter_simple(builder, dd_config.protocol, dd_config)
        }
        #[cfg(feature = "grafana")]
        LogExporterConfig::Grafana(grafana_config) => {
            build_vendor_log_exporter_simple(builder, grafana_config.protocol, grafana_config)
        }
        #[cfg(feature = "honeycomb")]
        LogExporterConfig::Honeycomb(honeycomb_config) => {
            build_vendor_log_exporter_simple(builder, honeycomb_config.protocol, honeycomb_config)
        }
        #[cfg(feature = "newrelic")]
        LogExporterConfig::Newrelic(nr_config) => {
            build_vendor_log_exporter_simple(builder, nr_config.protocol, nr_config)
        }
        #[cfg(feature = "aws")]
        LogExporterConfig::AwsLogs(aws_config) => {
            // AWS CloudWatch Logs only supports HTTP
            let otlp_config: OtlpHttpExporterConfig = aws_config.into();
            let exporter = build_otlp_http_log_exporter(&otlp_config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
    }
}

fn add_batch_processor(
    builder: opentelemetry_sdk::logs::LoggerProviderBuilder,
    exporter_config: &LogExporterConfig,
    batch_config: &crate::config::BatchLogProcessorConfig,
) -> Result<opentelemetry_sdk::logs::LoggerProviderBuilder, InitError> {
    use crate::processors::logs::build_batch_log_processor;

    match exporter_config {
        LogExporterConfig::Console(_) => {
            let exporter = opentelemetry_stdout::LogExporter::default();
            let processor = build_batch_log_processor(exporter, batch_config);
            Ok(builder.with_log_processor(processor))
        }
        LogExporterConfig::OtlpHttp(otlp_config) => {
            let exporter = build_otlp_http_log_exporter(otlp_config)?;
            let processor = build_batch_log_processor(exporter, batch_config);
            Ok(builder.with_log_processor(processor))
        }
        #[cfg(feature = "otlp")]
        LogExporterConfig::OtlpGrpc(grpc_config) => {
            let exporter = crate::exporters::build_otlp_grpc_log_exporter(grpc_config)?;
            let processor = build_batch_log_processor(exporter, batch_config);
            Ok(builder.with_log_processor(processor))
        }
        #[cfg(feature = "datadog")]
        LogExporterConfig::DatadogNative(_) => Err(InitError::Exporter {
            exporter: "datadog_native".to_string(),
            reason: "Datadog native log exporter not yet implemented".to_string(),
        }),
        #[cfg(feature = "datadog")]
        LogExporterConfig::DatadogOtlp(dd_config) => {
            build_vendor_log_exporter_batch(builder, dd_config.protocol, dd_config, batch_config)
        }
        #[cfg(feature = "grafana")]
        LogExporterConfig::Grafana(grafana_config) => build_vendor_log_exporter_batch(
            builder,
            grafana_config.protocol,
            grafana_config,
            batch_config,
        ),
        #[cfg(feature = "honeycomb")]
        LogExporterConfig::Honeycomb(honeycomb_config) => build_vendor_log_exporter_batch(
            builder,
            honeycomb_config.protocol,
            honeycomb_config,
            batch_config,
        ),
        #[cfg(feature = "newrelic")]
        LogExporterConfig::Newrelic(nr_config) => {
            build_vendor_log_exporter_batch(builder, nr_config.protocol, nr_config, batch_config)
        }
        #[cfg(feature = "aws")]
        LogExporterConfig::AwsLogs(aws_config) => {
            // AWS CloudWatch Logs only supports HTTP
            let otlp_config: OtlpHttpExporterConfig = aws_config.into();
            let exporter = build_otlp_http_log_exporter(&otlp_config)?;
            let processor = build_batch_log_processor(exporter, batch_config);
            Ok(builder.with_log_processor(processor))
        }
    }
}

fn add_rate_limited_processor(
    builder: opentelemetry_sdk::logs::LoggerProviderBuilder,
    exporter_config: &LogExporterConfig,
    rate_limited_config: &crate::config::RateLimitedLogProcessorConfig,
) -> Result<opentelemetry_sdk::logs::LoggerProviderBuilder, InitError> {
    use crate::processors::logs::build_rate_limited_log_processor;

    match exporter_config {
        LogExporterConfig::Console(_) => {
            let exporter = opentelemetry_stdout::LogExporter::default();
            let processor = build_rate_limited_log_processor(exporter, rate_limited_config);
            Ok(builder.with_log_processor(processor))
        }
        LogExporterConfig::OtlpHttp(otlp_config) => {
            let exporter = build_otlp_http_log_exporter(otlp_config)?;
            let processor = build_rate_limited_log_processor(exporter, rate_limited_config);
            Ok(builder.with_log_processor(processor))
        }
        #[cfg(feature = "otlp")]
        LogExporterConfig::OtlpGrpc(grpc_config) => {
            let exporter = crate::exporters::build_otlp_grpc_log_exporter(grpc_config)?;
            let processor = build_rate_limited_log_processor(exporter, rate_limited_config);
            Ok(builder.with_log_processor(processor))
        }
        #[cfg(feature = "datadog")]
        LogExporterConfig::DatadogNative(_) => Err(InitError::Exporter {
            exporter: "datadog_native".to_string(),
            reason: "Datadog native log exporter not yet implemented".to_string(),
        }),
        #[cfg(feature = "datadog")]
        LogExporterConfig::DatadogOtlp(dd_config) => build_vendor_log_exporter_rate_limited(
            builder,
            dd_config.protocol,
            dd_config,
            rate_limited_config,
        ),
        #[cfg(feature = "grafana")]
        LogExporterConfig::Grafana(grafana_config) => build_vendor_log_exporter_rate_limited(
            builder,
            grafana_config.protocol,
            grafana_config,
            rate_limited_config,
        ),
        #[cfg(feature = "honeycomb")]
        LogExporterConfig::Honeycomb(honeycomb_config) => build_vendor_log_exporter_rate_limited(
            builder,
            honeycomb_config.protocol,
            honeycomb_config,
            rate_limited_config,
        ),
        #[cfg(feature = "newrelic")]
        LogExporterConfig::Newrelic(nr_config) => build_vendor_log_exporter_rate_limited(
            builder,
            nr_config.protocol,
            nr_config,
            rate_limited_config,
        ),
        #[cfg(feature = "aws")]
        LogExporterConfig::AwsLogs(aws_config) => {
            // AWS CloudWatch Logs only supports HTTP
            let otlp_config: OtlpHttpExporterConfig = aws_config.into();
            let exporter = build_otlp_http_log_exporter(&otlp_config)?;
            let processor = build_rate_limited_log_processor(exporter, rate_limited_config);
            Ok(builder.with_log_processor(processor))
        }
    }
}

#[cfg(feature = "otlp")]
fn build_otlp_http_log_exporter(
    config: &OtlpHttpExporterConfig,
) -> Result<opentelemetry_otlp::LogExporter, InitError> {
    crate::exporters::build_otlp_log_exporter(config)
}

#[cfg(not(feature = "otlp"))]
fn build_otlp_http_log_exporter(
    _config: &OtlpHttpExporterConfig,
) -> Result<opentelemetry_stdout::LogExporter, InitError> {
    Err(InitError::Exporter {
        exporter: "otlp_http".to_string(),
        reason: "OTLP exporter requires the 'otlp' feature".to_string(),
    })
}

/// Build a vendor log exporter with simple processor, respecting protocol choice.
#[cfg(feature = "otlp")]
fn build_vendor_log_exporter_simple<T>(
    builder: opentelemetry_sdk::logs::LoggerProviderBuilder,
    protocol: Protocol,
    config: &T,
) -> Result<opentelemetry_sdk::logs::LoggerProviderBuilder, InitError>
where
    for<'a> &'a T: Into<OtlpHttpExporterConfig> + Into<OtlpGrpcExporterConfig>,
{
    match protocol {
        Protocol::Http => {
            let otlp_config: OtlpHttpExporterConfig = config.into();
            let exporter = build_otlp_http_log_exporter(&otlp_config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
        Protocol::Grpc => {
            let otlp_config: OtlpGrpcExporterConfig = config.into();
            let exporter = crate::exporters::build_otlp_grpc_log_exporter(&otlp_config)?;
            Ok(builder.with_simple_exporter(exporter))
        }
    }
}

#[cfg(not(feature = "otlp"))]
fn build_vendor_log_exporter_simple<T>(
    _builder: opentelemetry_sdk::logs::LoggerProviderBuilder,
    _protocol: Protocol,
    _config: &T,
) -> Result<opentelemetry_sdk::logs::LoggerProviderBuilder, InitError>
where
    for<'a> &'a T: Into<OtlpHttpExporterConfig> + Into<OtlpGrpcExporterConfig>,
{
    Err(InitError::Exporter {
        exporter: "otlp".to_string(),
        reason: "OTLP exporter requires the 'otlp' feature".to_string(),
    })
}

/// Build a vendor log exporter with batch processor, respecting protocol choice.
#[cfg(feature = "otlp")]
fn build_vendor_log_exporter_batch<T>(
    builder: opentelemetry_sdk::logs::LoggerProviderBuilder,
    protocol: Protocol,
    config: &T,
    batch_config: &crate::config::BatchLogProcessorConfig,
) -> Result<opentelemetry_sdk::logs::LoggerProviderBuilder, InitError>
where
    for<'a> &'a T: Into<OtlpHttpExporterConfig> + Into<OtlpGrpcExporterConfig>,
{
    use crate::processors::logs::build_batch_log_processor;

    match protocol {
        Protocol::Http => {
            let otlp_config: OtlpHttpExporterConfig = config.into();
            let exporter = build_otlp_http_log_exporter(&otlp_config)?;
            let processor = build_batch_log_processor(exporter, batch_config);
            Ok(builder.with_log_processor(processor))
        }
        Protocol::Grpc => {
            let otlp_config: OtlpGrpcExporterConfig = config.into();
            let exporter = crate::exporters::build_otlp_grpc_log_exporter(&otlp_config)?;
            let processor = build_batch_log_processor(exporter, batch_config);
            Ok(builder.with_log_processor(processor))
        }
    }
}

#[cfg(not(feature = "otlp"))]
fn build_vendor_log_exporter_batch<T>(
    _builder: opentelemetry_sdk::logs::LoggerProviderBuilder,
    _protocol: Protocol,
    _config: &T,
    _batch_config: &crate::config::BatchLogProcessorConfig,
) -> Result<opentelemetry_sdk::logs::LoggerProviderBuilder, InitError>
where
    for<'a> &'a T: Into<OtlpHttpExporterConfig> + Into<OtlpGrpcExporterConfig>,
{
    Err(InitError::Exporter {
        exporter: "otlp".to_string(),
        reason: "OTLP exporter requires the 'otlp' feature".to_string(),
    })
}

/// Build a vendor log exporter with rate-limited processor, respecting protocol choice.
#[cfg(feature = "otlp")]
fn build_vendor_log_exporter_rate_limited<T>(
    builder: opentelemetry_sdk::logs::LoggerProviderBuilder,
    protocol: Protocol,
    config: &T,
    rate_limited_config: &crate::config::RateLimitedLogProcessorConfig,
) -> Result<opentelemetry_sdk::logs::LoggerProviderBuilder, InitError>
where
    for<'a> &'a T: Into<OtlpHttpExporterConfig> + Into<OtlpGrpcExporterConfig>,
{
    use crate::processors::logs::build_rate_limited_log_processor;

    match protocol {
        Protocol::Http => {
            let otlp_config: OtlpHttpExporterConfig = config.into();
            let exporter = build_otlp_http_log_exporter(&otlp_config)?;
            let processor = build_rate_limited_log_processor(exporter, rate_limited_config);
            Ok(builder.with_log_processor(processor))
        }
        Protocol::Grpc => {
            let otlp_config: OtlpGrpcExporterConfig = config.into();
            let exporter = crate::exporters::build_otlp_grpc_log_exporter(&otlp_config)?;
            let processor = build_rate_limited_log_processor(exporter, rate_limited_config);
            Ok(builder.with_log_processor(processor))
        }
    }
}

#[cfg(not(feature = "otlp"))]
fn build_vendor_log_exporter_rate_limited<T>(
    _builder: opentelemetry_sdk::logs::LoggerProviderBuilder,
    _protocol: Protocol,
    _config: &T,
    _rate_limited_config: &crate::config::RateLimitedLogProcessorConfig,
) -> Result<opentelemetry_sdk::logs::LoggerProviderBuilder, InitError>
where
    for<'a> &'a T: Into<OtlpHttpExporterConfig> + Into<OtlpGrpcExporterConfig>,
{
    Err(InitError::Exporter {
        exporter: "otlp".to_string(),
        reason: "OTLP exporter requires the 'otlp' feature".to_string(),
    })
}
