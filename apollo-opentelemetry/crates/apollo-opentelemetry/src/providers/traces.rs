//! Tracer provider builder.
//!
//! See the [OpenTelemetry Tracing SDK specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/)
//! for details.

use opentelemetry_sdk::Resource;
use opentelemetry_sdk::trace::{
    BatchSpanProcessor, SdkTracerProvider, SpanLimits, TracerProviderBuilder,
};

use crate::InitError;
use crate::config::BatchProcessorConfig;
use crate::config::RateLimitedProcessorConfig;
use crate::config::traces::{
    BatchSpanProcessorConfig, RateLimitedSpanProcessorConfig, SpanLimitsConfig,
};
use crate::config::{OpenTelemetryConfig, SpanExporter, SpanProcessor};
use crate::error::ExporterKind;
use crate::exporters::instrumented::InstrumentedSpanExporter;
#[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
use crate::processors::trace::DatadogFilteringProcessor;
#[cfg(feature = "datadog-otlp")]
use crate::processors::trace::DatadogFullStreamProcessor;
#[cfg(feature = "datadog-otlp")]
use crate::processors::trace::DatadogMeasuredProcessor;
use crate::processors::trace::RateLimitedSpanProcessor;
#[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
use crate::providers::datadog_agent_sampler::DatadogAgentSampler;
use opentelemetry_sdk::trace::SimpleSpanProcessor;

/// Build a TracerProvider from configuration.
///
/// `code_processors` are the span processors added in code. They come before the configured
/// processors and, like them, are kept from spans the configured sampler rejected.
pub(crate) fn build_tracer_provider(
    config: &OpenTelemetryConfig,
    resource: Resource,
    code_processors: Vec<Box<dyn opentelemetry_sdk::trace::SpanProcessor>>,
) -> Result<SdkTracerProvider, InitError> {
    let mut builder = SdkTracerProvider::builder().with_resource(resource);

    builder = builder.with_span_limits(SpanLimits::from(&config.tracer_provider.limits));

    let datadog = DatadogSetup::new(config);

    let base_sampler = opentelemetry_sdk::trace::Sampler::from(&config.tracer_provider.sampler);
    builder = datadog.install_sampler(builder, base_sampler);

    for processor in code_processors {
        builder = add_non_datadog_processor(builder, CodeProcessor(processor), &datadog);
    }

    for processor in &config.tracer_provider.processors {
        builder = add_span_processor(builder, processor, &datadog)?;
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

/// How the span processors connect to Datadog.
#[derive(Default)]
struct DatadogSetup {
    /// Whether any Datadog exporter is configured, so `DatadogAgentSampler` tags every span with
    /// a Datadog sampling priority.
    #[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
    priority_sampling: bool,
    /// Whether a local Datadog agent is configured (an OTLP exporter without an API key). The
    /// agent computes APM metrics from every span, so spans the configured sampler rejects are
    /// recorded for it, and every other processor filters them out. Without one nothing consumes
    /// those spans, so they are dropped.
    #[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
    full_stream: bool,
}

impl DatadogSetup {
    #[cfg(not(any(feature = "datadog", feature = "datadog-otlp")))]
    fn new(_config: &OpenTelemetryConfig) -> Self {
        Self::default()
    }

    #[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
    fn new(config: &OpenTelemetryConfig) -> Self {
        let targets: Vec<_> = config
            .tracer_provider
            .processors
            .iter()
            .filter_map(|processor| datadog_target(processor_exporter(processor)))
            .collect();
        Self {
            priority_sampling: !targets.is_empty(),
            full_stream: targets.contains(&DatadogTarget::LocalAgent),
        }
    }

    /// Installs the configured sampler, wrapped in `DatadogAgentSampler` when a Datadog exporter
    /// is configured.
    fn install_sampler(
        &self,
        builder: TracerProviderBuilder,
        base: opentelemetry_sdk::trace::Sampler,
    ) -> TracerProviderBuilder {
        #[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
        if self.priority_sampling {
            let mut sampler = DatadogAgentSampler::new(base);
            if !self.full_stream {
                sampler = sampler.dropping_unsampled();
            }
            return builder.with_sampler(sampler);
        }
        builder.with_sampler(base)
    }
}

/// Returns the exporter from a span processor config.
fn processor_exporter(processor: &SpanProcessor) -> &SpanExporter {
    match processor {
        SpanProcessor::Batch(b) => &b.exporter,
        SpanProcessor::Simple(s) => &s.exporter,
        SpanProcessor::RateLimited(r) => &r.exporter,
    }
}

/// Where a Datadog exporter sends spans.
#[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
#[derive(Debug, PartialEq)]
enum DatadogTarget {
    /// A local Datadog agent, which receives every span to compute APM metrics.
    LocalAgent,
    /// Datadog's cloud intake, which bills per span and receives only sampled spans.
    CloudIntake,
}

#[cfg(feature = "datadog-otlp")]
impl DatadogTarget {
    /// The API key tells the two OTLP targets apart: only the cloud intake needs one.
    fn otlp(has_api_key: bool) -> Self {
        if has_api_key {
            Self::CloudIntake
        } else {
            Self::LocalAgent
        }
    }
}

/// Returns where `exporter` sends spans, or `None` when it is not a Datadog exporter.
#[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
fn datadog_target(exporter: &SpanExporter) -> Option<DatadogTarget> {
    match exporter {
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlpHttp(config) => {
            Some(DatadogTarget::otlp(config.api_key.is_some()))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlpGrpc(config) => {
            Some(DatadogTarget::otlp(config.api_key.is_some()))
        }
        _ => None,
    }
}

/// Adds a non-Datadog span processor, wrapping it in `DatadogFilteringProcessor` when a local
/// Datadog agent receives the full stream, so it only receives spans the configured sampler kept.
#[cfg_attr(
    not(any(feature = "datadog", feature = "datadog-otlp")),
    allow(unused_variables)
)]
fn add_non_datadog_processor(
    builder: TracerProviderBuilder,
    processor: impl opentelemetry_sdk::trace::SpanProcessor + 'static,
    datadog: &DatadogSetup,
) -> TracerProviderBuilder {
    #[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
    if datadog.full_stream {
        return builder.with_span_processor(DatadogFilteringProcessor::new(processor));
    }
    builder.with_span_processor(processor)
}

/// A span processor added in code, boxed so it can be wrapped like a configured one.
#[derive(Debug)]
struct CodeProcessor(Box<dyn opentelemetry_sdk::trace::SpanProcessor>);

impl opentelemetry_sdk::trace::SpanProcessor for CodeProcessor {
    fn on_start(&self, span: &mut opentelemetry_sdk::trace::Span, cx: &opentelemetry::Context) {
        self.0.on_start(span, cx);
    }

    fn on_end(&self, span: opentelemetry_sdk::trace::SpanData) {
        self.0.on_end(span);
    }

    fn force_flush(&self) -> opentelemetry_sdk::error::OTelSdkResult {
        self.0.force_flush()
    }

    fn shutdown_with_timeout(
        &self,
        timeout: std::time::Duration,
    ) -> opentelemetry_sdk::error::OTelSdkResult {
        self.0.shutdown_with_timeout(timeout)
    }

    fn shutdown(&self) -> opentelemetry_sdk::error::OTelSdkResult {
        self.0.shutdown()
    }

    fn set_resource(&mut self, resource: &Resource) {
        self.0.set_resource(resource);
    }
}

/// Adds a Datadog OTLP exporter's processor. The Datadog agent's OTLP receiver derives span
/// naming and error tags itself, so neither is added here.
///
/// The API key tells the two OTLP targets apart. Without one the target is a local agent, which
/// receives every span to compute APM metrics from the full stream. With one it is Datadog's
/// cloud intake, which bills for every span it ingests, so it receives only the spans the
/// configured sampler keeps.
#[cfg(feature = "datadog-otlp")]
fn add_datadog_otlp_processor(
    builder: TracerProviderBuilder,
    processor: impl opentelemetry_sdk::trace::SpanProcessor + 'static,
    cloud_intake: bool,
    datadog: &DatadogSetup,
) -> TracerProviderBuilder {
    if !cloud_intake {
        return builder.with_span_processor(DatadogMeasuredProcessor::new(
            DatadogFullStreamProcessor::new(processor),
        ));
    }
    if datadog.full_stream {
        return builder.with_span_processor(DatadogMeasuredProcessor::new(
            DatadogFilteringProcessor::new(processor),
        ));
    }
    builder.with_span_processor(DatadogMeasuredProcessor::new(processor))
}

fn add_span_processor(
    builder: TracerProviderBuilder,
    config: &SpanProcessor,
    datadog: &DatadogSetup,
) -> Result<TracerProviderBuilder, InitError> {
    match config {
        SpanProcessor::Batch(batch_config) => {
            add_batch_span_processor(builder, batch_config, datadog)
        }
        SpanProcessor::Simple(simple_config) => {
            add_simple_span_processor(builder, &simple_config.exporter, datadog)
        }
        SpanProcessor::RateLimited(config) => {
            add_rate_limited_span_processor(builder, config, datadog)
        }
    }
}

fn add_simple_span_processor(
    #[allow(unused_variables)] builder: TracerProviderBuilder,
    exporter_config: &SpanExporter,
    datadog: &DatadogSetup,
) -> Result<TracerProviderBuilder, InitError> {
    match exporter_config {
        #[cfg(feature = "otlp")]
        SpanExporter::OtlpHttp(config) => {
            let exporter = crate::exporters::otlp::build_otlp_span_exporter(config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::OtlpHttp,
                Some(&config.endpoint),
            );
            Ok(add_non_datadog_processor(
                builder,
                SimpleSpanProcessor::new(exporter),
                datadog,
            ))
        }
        #[cfg(feature = "otlp")]
        SpanExporter::OtlpGrpc(config) => {
            let exporter = crate::exporters::otlp::build_otlp_grpc_span_exporter(config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::OtlpGrpc,
                Some(&config.endpoint),
            );
            Ok(add_non_datadog_processor(
                builder,
                SimpleSpanProcessor::new(exporter),
                datadog,
            ))
        }
        #[cfg(feature = "honeycomb")]
        SpanExporter::HoneycombHttp(config) => {
            let exporter = crate::exporters::honeycomb::build_http_span_exporter(config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::HoneycombHttp,
                Some(&config.endpoint),
            );
            Ok(add_non_datadog_processor(
                builder,
                SimpleSpanProcessor::new(exporter),
                datadog,
            ))
        }
        #[cfg(feature = "honeycomb")]
        SpanExporter::HoneycombGrpc(config) => {
            let exporter = crate::exporters::honeycomb::build_grpc_span_exporter(config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::HoneycombGrpc,
                Some(&config.endpoint),
            );
            Ok(add_non_datadog_processor(
                builder,
                SimpleSpanProcessor::new(exporter),
                datadog,
            ))
        }
        #[cfg(feature = "new-relic")]
        SpanExporter::NewRelicHttp(config) => {
            let exporter = crate::exporters::new_relic::build_http_span_exporter(config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::NewRelicHttp,
                Some(&config.endpoint),
            );
            Ok(add_non_datadog_processor(
                builder,
                SimpleSpanProcessor::new(exporter),
                datadog,
            ))
        }
        #[cfg(feature = "new-relic")]
        SpanExporter::NewRelicGrpc(config) => {
            let exporter = crate::exporters::new_relic::build_grpc_span_exporter(config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::NewRelicGrpc,
                Some(&config.endpoint),
            );
            Ok(add_non_datadog_processor(
                builder,
                SimpleSpanProcessor::new(exporter),
                datadog,
            ))
        }
        #[cfg(feature = "grafana-cloud")]
        SpanExporter::GrafanaCloud(config) => {
            let exporter = crate::exporters::grafana_cloud::build_http_span_exporter(config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::GrafanaCloudHttp,
                Some(&config.endpoint),
            );
            Ok(add_non_datadog_processor(
                builder,
                SimpleSpanProcessor::new(exporter),
                datadog,
            ))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlpHttp(config) => {
            let exporter = crate::exporters::datadog_otlp::build_http_span_exporter(config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::DatadogOtlpHttp,
                Some(&config.endpoint),
            );
            Ok(add_datadog_otlp_processor(
                builder,
                SimpleSpanProcessor::new(exporter),
                config.api_key.is_some(),
                datadog,
            ))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlpGrpc(config) => {
            let exporter = crate::exporters::datadog_otlp::build_grpc_span_exporter(config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::DatadogOtlpGrpc,
                Some(&config.endpoint),
            );
            Ok(add_datadog_otlp_processor(
                builder,
                SimpleSpanProcessor::new(exporter),
                config.api_key.is_some(),
                datadog,
            ))
        }
        #[cfg(feature = "datadog")]
        SpanExporter::DatadogNative(_) => Err(InitError::Exporter {
            exporter: ExporterKind::DatadogNative,
            reason: "Datadog native exporter is not yet implemented".to_string(),
        }),

        SpanExporter::Console(config) => {
            let exporter = apollo_opentelemetry_stdout::__private::StdoutSpanExporter::with_writer(
                config.format.into(),
                config.target.into(),
                config.use_color(),
            );
            let exporter = InstrumentedSpanExporter::new(exporter, ExporterKind::Console, None);
            Ok(add_non_datadog_processor(
                builder,
                SimpleSpanProcessor::new(exporter),
                datadog,
            ))
        }
    }
}

fn add_batch_span_processor(
    #[allow(unused_variables)] builder: TracerProviderBuilder,
    config: &BatchSpanProcessorConfig,
    datadog: &DatadogSetup,
) -> Result<TracerProviderBuilder, InitError> {
    #[allow(unused_variables)]
    let batch_config = config.to_trace_batch_config();
    match &config.exporter {
        #[cfg(feature = "otlp")]
        SpanExporter::OtlpHttp(exporter_config) => {
            let exporter = crate::exporters::otlp::build_otlp_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::OtlpHttp,
                Some(&exporter_config.endpoint),
            );
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            Ok(add_non_datadog_processor(builder, batch_processor, datadog))
        }
        #[cfg(feature = "otlp")]
        SpanExporter::OtlpGrpc(exporter_config) => {
            let exporter = crate::exporters::otlp::build_otlp_grpc_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::OtlpGrpc,
                Some(&exporter_config.endpoint),
            );
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            Ok(add_non_datadog_processor(builder, batch_processor, datadog))
        }
        #[cfg(feature = "honeycomb")]
        SpanExporter::HoneycombHttp(exporter_config) => {
            let exporter = crate::exporters::honeycomb::build_http_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::HoneycombHttp,
                Some(&exporter_config.endpoint),
            );
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            Ok(add_non_datadog_processor(builder, batch_processor, datadog))
        }
        #[cfg(feature = "honeycomb")]
        SpanExporter::HoneycombGrpc(exporter_config) => {
            let exporter = crate::exporters::honeycomb::build_grpc_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::HoneycombGrpc,
                Some(&exporter_config.endpoint),
            );
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            Ok(add_non_datadog_processor(builder, batch_processor, datadog))
        }
        #[cfg(feature = "new-relic")]
        SpanExporter::NewRelicHttp(exporter_config) => {
            let exporter = crate::exporters::new_relic::build_http_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::NewRelicHttp,
                Some(&exporter_config.endpoint),
            );
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            Ok(add_non_datadog_processor(builder, batch_processor, datadog))
        }
        #[cfg(feature = "new-relic")]
        SpanExporter::NewRelicGrpc(exporter_config) => {
            let exporter = crate::exporters::new_relic::build_grpc_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::NewRelicGrpc,
                Some(&exporter_config.endpoint),
            );
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            Ok(add_non_datadog_processor(builder, batch_processor, datadog))
        }
        #[cfg(feature = "grafana-cloud")]
        SpanExporter::GrafanaCloud(exporter_config) => {
            let exporter =
                crate::exporters::grafana_cloud::build_http_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::GrafanaCloudHttp,
                Some(&exporter_config.endpoint),
            );
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            Ok(add_non_datadog_processor(builder, batch_processor, datadog))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlpHttp(exporter_config) => {
            let exporter =
                crate::exporters::datadog_otlp::build_http_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::DatadogOtlpHttp,
                Some(&exporter_config.endpoint),
            );
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            Ok(add_datadog_otlp_processor(
                builder,
                batch_processor,
                exporter_config.api_key.is_some(),
                datadog,
            ))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlpGrpc(exporter_config) => {
            let exporter =
                crate::exporters::datadog_otlp::build_grpc_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::DatadogOtlpGrpc,
                Some(&exporter_config.endpoint),
            );
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            Ok(add_datadog_otlp_processor(
                builder,
                batch_processor,
                exporter_config.api_key.is_some(),
                datadog,
            ))
        }
        #[cfg(feature = "datadog")]
        SpanExporter::DatadogNative(_) => Err(InitError::Exporter {
            exporter: ExporterKind::DatadogNative,
            reason: "Datadog native exporter is not yet implemented".to_string(),
        }),

        SpanExporter::Console(config) => {
            let exporter = apollo_opentelemetry_stdout::__private::StdoutSpanExporter::with_writer(
                config.format.into(),
                config.target.into(),
                config.use_color(),
            );
            let exporter = InstrumentedSpanExporter::new(exporter, ExporterKind::Console, None);
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            Ok(add_non_datadog_processor(builder, batch_processor, datadog))
        }
    }
}

#[allow(unused_variables)]
fn add_rate_limited_span_processor(
    builder: TracerProviderBuilder,
    config: &RateLimitedSpanProcessorConfig,
    datadog: &DatadogSetup,
) -> Result<TracerProviderBuilder, InitError> {
    let batch_config = config.to_trace_batch_config();
    let max_rate = config.max_rate();
    match &config.exporter {
        #[cfg(feature = "otlp")]
        SpanExporter::OtlpHttp(exporter_config) => {
            let exporter = crate::exporters::otlp::build_otlp_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::OtlpHttp,
                Some(&exporter_config.endpoint),
            );
            let instance_id = exporter.instance_id();
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let rate_limited = RateLimitedSpanProcessor::new(
                batch_processor,
                max_rate,
                ExporterKind::OtlpHttp,
                instance_id,
            );
            Ok(add_non_datadog_processor(builder, rate_limited, datadog))
        }
        #[cfg(feature = "otlp")]
        SpanExporter::OtlpGrpc(exporter_config) => {
            let exporter = crate::exporters::otlp::build_otlp_grpc_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::OtlpGrpc,
                Some(&exporter_config.endpoint),
            );
            let instance_id = exporter.instance_id();
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let rate_limited = RateLimitedSpanProcessor::new(
                batch_processor,
                max_rate,
                ExporterKind::OtlpGrpc,
                instance_id,
            );
            Ok(add_non_datadog_processor(builder, rate_limited, datadog))
        }
        #[cfg(feature = "honeycomb")]
        SpanExporter::HoneycombHttp(exporter_config) => {
            let exporter = crate::exporters::honeycomb::build_http_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::HoneycombHttp,
                Some(&exporter_config.endpoint),
            );
            let instance_id = exporter.instance_id();
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let rate_limited = RateLimitedSpanProcessor::new(
                batch_processor,
                max_rate,
                ExporterKind::HoneycombHttp,
                instance_id,
            );
            Ok(add_non_datadog_processor(builder, rate_limited, datadog))
        }
        #[cfg(feature = "honeycomb")]
        SpanExporter::HoneycombGrpc(exporter_config) => {
            let exporter = crate::exporters::honeycomb::build_grpc_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::HoneycombGrpc,
                Some(&exporter_config.endpoint),
            );
            let instance_id = exporter.instance_id();
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let rate_limited = RateLimitedSpanProcessor::new(
                batch_processor,
                max_rate,
                ExporterKind::HoneycombGrpc,
                instance_id,
            );
            Ok(add_non_datadog_processor(builder, rate_limited, datadog))
        }
        #[cfg(feature = "new-relic")]
        SpanExporter::NewRelicHttp(exporter_config) => {
            let exporter = crate::exporters::new_relic::build_http_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::NewRelicHttp,
                Some(&exporter_config.endpoint),
            );
            let instance_id = exporter.instance_id();
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let rate_limited = RateLimitedSpanProcessor::new(
                batch_processor,
                max_rate,
                ExporterKind::NewRelicHttp,
                instance_id,
            );
            Ok(add_non_datadog_processor(builder, rate_limited, datadog))
        }
        #[cfg(feature = "new-relic")]
        SpanExporter::NewRelicGrpc(exporter_config) => {
            let exporter = crate::exporters::new_relic::build_grpc_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::NewRelicGrpc,
                Some(&exporter_config.endpoint),
            );
            let instance_id = exporter.instance_id();
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let rate_limited = RateLimitedSpanProcessor::new(
                batch_processor,
                max_rate,
                ExporterKind::NewRelicGrpc,
                instance_id,
            );
            Ok(add_non_datadog_processor(builder, rate_limited, datadog))
        }
        #[cfg(feature = "grafana-cloud")]
        SpanExporter::GrafanaCloud(exporter_config) => {
            let exporter =
                crate::exporters::grafana_cloud::build_http_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::GrafanaCloudHttp,
                Some(&exporter_config.endpoint),
            );
            let instance_id = exporter.instance_id();
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let rate_limited = RateLimitedSpanProcessor::new(
                batch_processor,
                max_rate,
                ExporterKind::GrafanaCloudHttp,
                instance_id,
            );
            Ok(add_non_datadog_processor(builder, rate_limited, datadog))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlpHttp(exporter_config) => {
            let exporter =
                crate::exporters::datadog_otlp::build_http_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::DatadogOtlpHttp,
                Some(&exporter_config.endpoint),
            );
            let instance_id = exporter.instance_id();
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let rate_limited = RateLimitedSpanProcessor::new(
                batch_processor,
                max_rate,
                ExporterKind::DatadogOtlpHttp,
                instance_id,
            );
            Ok(add_datadog_otlp_processor(
                builder,
                rate_limited,
                exporter_config.api_key.is_some(),
                datadog,
            ))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlpGrpc(exporter_config) => {
            let exporter =
                crate::exporters::datadog_otlp::build_grpc_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::DatadogOtlpGrpc,
                Some(&exporter_config.endpoint),
            );
            let instance_id = exporter.instance_id();
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let rate_limited = RateLimitedSpanProcessor::new(
                batch_processor,
                max_rate,
                ExporterKind::DatadogOtlpGrpc,
                instance_id,
            );
            Ok(add_datadog_otlp_processor(
                builder,
                rate_limited,
                exporter_config.api_key.is_some(),
                datadog,
            ))
        }
        #[cfg(feature = "datadog")]
        SpanExporter::DatadogNative(_) => Err(InitError::Exporter {
            exporter: ExporterKind::DatadogNative,
            reason: "Datadog native exporter is not yet implemented".to_string(),
        }),

        SpanExporter::Console(exporter_config) => {
            let exporter = apollo_opentelemetry_stdout::__private::StdoutSpanExporter::with_writer(
                exporter_config.format.into(),
                exporter_config.target.into(),
                exporter_config.use_color(),
            );
            let exporter = InstrumentedSpanExporter::new(exporter, ExporterKind::Console, None);
            let instance_id = exporter.instance_id();
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();

            let rate_limited = RateLimitedSpanProcessor::new(
                batch_processor,
                max_rate,
                ExporterKind::Console,
                instance_id,
            );
            Ok(add_non_datadog_processor(builder, rate_limited, datadog))
        }
    }
}

#[cfg(test)]
mod tests {
    use apollo_configuration::ConfigParser;

    use super::*;

    #[test]
    fn span_limits_conversion() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  limits:
                    attribute_count_limit: 64
                    event_count_limit: 256
                    link_count_limit: 32
                    event_attribute_count_limit: 16
                    link_attribute_count_limit: 8
            "})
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
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors: []
            "})
            .unwrap();

        let limits_config = &config.tracer_provider.limits;
        let limits: SpanLimits = limits_config.into();

        assert_eq!(limits.max_attributes_per_span, 128);
        assert_eq!(limits.max_events_per_span, 128);
        assert_eq!(limits.max_links_per_span, 128);
        assert_eq!(limits.max_attributes_per_event, 128);
        assert_eq!(limits.max_attributes_per_link, 128);
    }

    #[cfg(feature = "otlp")]
    #[test]
    fn build_tracer_provider_with_otlp_http() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "})
            .unwrap();

        let processors = Vec::new();
        let result = build_tracer_provider(&config, (&config.resource).into(), processors);
        assert!(result.is_ok());
    }

    #[test]
    fn build_tracer_provider_with_resource() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                resource:
                  attributes:
                    - name: service.name
                      value: test-service
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          console: {}
            "})
            .unwrap();

        let processors = Vec::new();
        let result = build_tracer_provider(&config, (&config.resource).into(), processors);
        assert!(result.is_ok());
    }

    #[test]
    fn build_tracer_provider_with_sampler() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  sampler:
                    trace_id_ratio_based:
                      ratio: 0.5
                  processors:
                    - batch:
                        exporter:
                          console: {}
            "})
            .unwrap();

        let processors = Vec::new();
        let result = build_tracer_provider(&config, (&config.resource).into(), processors);
        assert!(result.is_ok());
    }

    #[test]
    fn build_tracer_provider_with_simple_processor() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - simple:
                        exporter:
                          console: {}
            "})
            .unwrap();

        let processors = Vec::new();
        let result = build_tracer_provider(&config, (&config.resource).into(), processors);
        assert!(result.is_ok());
    }

    #[test]
    fn build_tracer_provider_with_batch_processor_custom_settings() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        schedule_delay: 1000
                        max_export_batch_size: 2500
                        max_queue_size: 1024
                        exporter:
                          console: {}
            "})
            .unwrap();

        let processors = Vec::new();
        let result = build_tracer_provider(&config, (&config.resource).into(), processors);
        assert!(result.is_ok());
    }

    #[test]
    fn build_tracer_provider_with_rate_limited_processor() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 100
                        exporter:
                          console: {}
            "})
            .unwrap();

        let processors = Vec::new();
        let result = build_tracer_provider(&config, (&config.resource).into(), processors);
        assert!(result.is_ok());
    }

    #[test]
    fn build_tracer_provider_with_rate_limited_processor_custom_batch_settings() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 500
                        schedule_delay: 1000
                        max_export_batch_size: 2500
                        max_queue_size: 1024
                        exporter:
                          console: {}
            "})
            .unwrap();

        let processors = Vec::new();
        let result = build_tracer_provider(&config, (&config.resource).into(), processors);
        assert!(result.is_ok());
    }

    #[cfg(feature = "otlp")]
    #[tokio::test]
    async fn build_tracer_provider_with_rate_limited_otlp_grpc() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 100
                        exporter:
                          otlp_grpc:
                            endpoint: http://localhost:4317
            "})
            .unwrap();

        let processors = Vec::new();
        let result = build_tracer_provider(&config, (&config.resource).into(), processors);
        assert!(result.is_ok());
    }

    #[cfg(feature = "honeycomb")]
    #[tokio::test]
    async fn build_tracer_provider_with_rate_limited_honeycomb() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 100
                        exporter:
                          honeycomb_http:
                            api_key: test-key
                            endpoint: https://api.honeycomb.io
            "})
            .unwrap();

        let processors = Vec::new();
        let result = build_tracer_provider(&config, (&config.resource).into(), processors);
        assert!(result.is_ok());
    }

    #[cfg(feature = "new-relic")]
    #[tokio::test]
    async fn build_tracer_provider_with_rate_limited_new_relic() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 100
                        exporter:
                          new_relic_http:
                            license_key: test-key
                            endpoint: https://otlp.nr-data.net:4318
            "})
            .unwrap();

        let processors = Vec::new();
        let result = build_tracer_provider(&config, (&config.resource).into(), processors);
        assert!(result.is_ok());
    }

    #[cfg(feature = "datadog-otlp")]
    #[tokio::test]
    async fn build_tracer_provider_with_rate_limited_datadog() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 100
                        exporter:
                          datadog_otlp_http:
                            api_key: test-key
                            endpoint: https://trace-otlp.intake.datadoghq.com/api/v0.2/traces
            "})
            .unwrap();

        let processors = Vec::new();
        let result = build_tracer_provider(&config, (&config.resource).into(), processors);
        assert!(result.is_ok());
    }

    /// Builds a provider whose sampler rejects everything, with `exporter` as its only exporter,
    /// and reports whether it still records the rejected span.
    #[cfg(feature = "datadog-otlp")]
    fn records_rejected_spans(exporter: &str) -> bool {
        use opentelemetry::trace::{Span as _, Tracer as _, TracerProvider as _};

        let yaml = format!(
            "tracer_provider:\n  sampler: always_off\n  processors:\n    - batch:\n        exporter:\n          {exporter}\n"
        );
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(&yaml)
            .unwrap();
        let provider =
            build_tracer_provider(&config, (&config.resource).into(), Vec::new()).unwrap();
        provider.tracer("test").start("span").is_recording()
    }

    #[cfg(feature = "datadog-otlp")]
    #[test]
    fn cloud_intake_alone_drops_rejected_spans() {
        assert!(!records_rejected_spans(
            "datadog_otlp_http: { api_key: test-key, endpoint: https://trace-otlp.intake.datadoghq.com/api/v0.2/traces }"
        ));
    }

    #[cfg(feature = "datadog-otlp")]
    #[test]
    fn local_otlp_agent_records_rejected_spans() {
        assert!(records_rejected_spans(
            "datadog_otlp_http: { endpoint: http://localhost:4318 }"
        ));
    }
}
