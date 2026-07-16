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
#[cfg(feature = "datadog")]
use crate::exporters::datadog_rate_feedback::RateFeedbackClient;
#[cfg(any(
    feature = "otlp",
    feature = "honeycomb",
    feature = "new-relic",
    feature = "grafana-cloud",
    feature = "datadog-otlp",
    feature = "datadog"
))]
use crate::exporters::instrumented::InstrumentedSpanExporter;
#[cfg(feature = "datadog")]
use crate::processors::trace::DatadogFilteringProcessor;
#[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
use crate::processors::trace::DatadogMeasuredProcessor;
#[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
use crate::processors::trace::DatadogSpanRenamingProcessor;
use crate::processors::trace::RateLimitedSpanProcessor;
#[cfg(feature = "datadog")]
use crate::providers::rate_table::RateTable;
#[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
use opentelemetry_sdk::trace::SimpleSpanProcessor;

/// Build a TracerProvider from configuration.
pub(crate) fn build_tracer_provider(
    config: &OpenTelemetryConfig,
    resource: Resource,
    mut builder: TracerProviderBuilder,
) -> Result<SdkTracerProvider, InitError> {
    builder = builder.with_resource(resource.clone());

    builder = builder.with_span_limits(SpanLimits::from(&config.tracer_provider.limits));

    // Extract service.name for Datadog exporters, which need it at build time.
    let service_name = resource
        .get(&opentelemetry::Key::from("service.name"))
        .map(|v| v.to_string());

    #[cfg(feature = "datadog")]
    let (agent_sampling_enabled, rate_table) = {
        let native_count = config
            .tracer_provider
            .processors
            .iter()
            .filter(|p| matches!(processor_exporter(p), SpanExporter::DatadogAgent(_)))
            .count();
        if native_count > 1 {
            return Err(InitError::DuplicateDatadogNativeExporter);
        }

        let sampling_enabled =
            config
                .tracer_provider
                .processors
                .iter()
                .any(|p| match processor_exporter(p) {
                    SpanExporter::DatadogAgent(cfg) => cfg.agent_sampling.enabled,
                    SpanExporter::DatadogAgentOtlp(cfg) => cfg.agent_sampling.enabled,
                    _ => false,
                });

        // Create a RateTable when rate_feedback is enabled on the native Datadog exporter.
        let rate_feedback_enabled = config.tracer_provider.processors.iter().any(|p| {
            matches!(
                processor_exporter(p),
                SpanExporter::DatadogAgent(cfg) if cfg.agent_sampling.rate_feedback
            )
        });
        let table = rate_feedback_enabled.then(|| std::sync::Arc::new(RateTable::new()));

        (sampling_enabled, table)
    };
    #[cfg(not(feature = "datadog"))]
    let agent_sampling_enabled = false;

    let base_sampler = opentelemetry_sdk::trace::Sampler::from(&config.tracer_provider.sampler);
    #[cfg(feature = "datadog")]
    let sampler: Box<dyn opentelemetry_sdk::trace::ShouldSample> = if agent_sampling_enabled {
        use crate::providers::datadog_agent_sampler::DatadogAgentSampler;
        let mut dd_sampler = DatadogAgentSampler::new(base_sampler);
        if let (Some(table), Some(name)) = (&rate_table, service_name.as_deref()) {
            dd_sampler = dd_sampler.with_rate_feedback(table.clone(), name);
        }
        Box::new(dd_sampler)
    } else {
        Box::new(base_sampler)
    };
    #[cfg(not(feature = "datadog"))]
    let sampler: Box<dyn opentelemetry_sdk::trace::ShouldSample> = Box::new(base_sampler);
    builder = builder.with_sampler(sampler);

    for processor in &config.tracer_provider.processors {
        builder = add_span_processor(
            builder,
            processor,
            service_name.as_deref(),
            agent_sampling_enabled,
            #[cfg(feature = "datadog")]
            rate_table.as_ref(),
        )?;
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

/// Returns the exporter from a span processor config.
fn processor_exporter(processor: &SpanProcessor) -> &SpanExporter {
    match processor {
        SpanProcessor::Batch(b) => &b.exporter,
        SpanProcessor::Simple(s) => &s.exporter,
        SpanProcessor::RateLimited(r) => &r.exporter,
    }
}

/// Returns true if the exporter is one of the Datadog variants.
#[cfg(feature = "datadog")]
fn is_datadog_exporter(exporter: &SpanExporter) -> bool {
    matches!(
        exporter,
        SpanExporter::DatadogAgent(_)
            | SpanExporter::DatadogAgentOtlp(_)
            | SpanExporter::DatadogOtlp(_)
            | SpanExporter::DatadogOtlpGrpc(_)
    )
}

/// Adds a simple (non-Datadog) exporter, wrapping it in `DatadogFilteringProcessor` when agent
/// sampling is active so it only receives spans the base sampler would have kept.
#[cfg_attr(not(feature = "datadog"), allow(unused_variables))]
fn add_non_datadog_simple(
    builder: TracerProviderBuilder,
    exporter: impl opentelemetry_sdk::trace::SpanExporter + 'static,
    agent_sampling_enabled: bool,
) -> TracerProviderBuilder {
    #[cfg(feature = "datadog")]
    if agent_sampling_enabled {
        return builder.with_span_processor(DatadogFilteringProcessor::new(
            SimpleSpanProcessor::new(exporter),
        ));
    }
    builder.with_simple_exporter(exporter)
}

/// Adds a non-Datadog span processor, wrapping it in `DatadogFilteringProcessor` when agent
/// sampling is active so it only receives spans the base sampler would have kept.
#[cfg_attr(not(feature = "datadog"), allow(unused_variables))]
fn add_non_datadog_processor(
    builder: TracerProviderBuilder,
    processor: impl opentelemetry_sdk::trace::SpanProcessor + 'static,
    agent_sampling_enabled: bool,
) -> TracerProviderBuilder {
    #[cfg(feature = "datadog")]
    if agent_sampling_enabled {
        return builder.with_span_processor(DatadogFilteringProcessor::new(processor));
    }
    builder.with_span_processor(processor)
}

fn add_span_processor(
    builder: TracerProviderBuilder,
    config: &SpanProcessor,
    service_name: Option<&str>,
    agent_sampling_enabled: bool,
    #[cfg(feature = "datadog")] rate_table: Option<&std::sync::Arc<RateTable>>,
) -> Result<TracerProviderBuilder, InitError> {
    match config {
        SpanProcessor::Batch(batch_config) => add_batch_span_processor(
            builder,
            batch_config,
            service_name,
            agent_sampling_enabled,
            #[cfg(feature = "datadog")]
            rate_table,
        ),
        SpanProcessor::Simple(simple_config) => add_simple_span_processor(
            builder,
            &simple_config.exporter,
            service_name,
            agent_sampling_enabled,
            #[cfg(feature = "datadog")]
            rate_table,
        ),
        SpanProcessor::RateLimited(config) => add_rate_limited_span_processor(
            builder,
            config,
            service_name,
            agent_sampling_enabled,
            #[cfg(feature = "datadog")]
            rate_table,
        ),
    }
}

fn add_simple_span_processor(
    #[allow(unused_variables)] builder: TracerProviderBuilder,
    exporter_config: &SpanExporter,
    #[allow(unused_variables)] service_name: Option<&str>,
    agent_sampling_enabled: bool,
    #[cfg(feature = "datadog")] rate_table: Option<&std::sync::Arc<RateTable>>,
) -> Result<TracerProviderBuilder, InitError> {
    match exporter_config {
        #[cfg(feature = "otlp")]
        SpanExporter::OtlpHttp(config) => {
            let exporter = crate::exporters::otlp::build_otlp_span_exporter(config)?;
            Ok(add_non_datadog_simple(
                builder,
                exporter,
                agent_sampling_enabled,
            ))
        }
        #[cfg(feature = "otlp")]
        SpanExporter::OtlpGrpc(config) => {
            let exporter = crate::exporters::otlp::build_otlp_grpc_span_exporter(config)?;
            Ok(add_non_datadog_simple(
                builder,
                exporter,
                agent_sampling_enabled,
            ))
        }
        #[cfg(feature = "honeycomb")]
        SpanExporter::HoneycombHttp(config) => {
            let exporter = crate::exporters::honeycomb::build_http_span_exporter(config)?;
            Ok(add_non_datadog_simple(
                builder,
                exporter,
                agent_sampling_enabled,
            ))
        }
        #[cfg(feature = "honeycomb")]
        SpanExporter::HoneycombGrpc(config) => {
            let exporter = crate::exporters::honeycomb::build_grpc_span_exporter(config)?;
            Ok(add_non_datadog_simple(
                builder,
                exporter,
                agent_sampling_enabled,
            ))
        }
        #[cfg(feature = "new-relic")]
        SpanExporter::NewRelicHttp(config) => {
            let exporter = crate::exporters::new_relic::build_http_span_exporter(config)?;
            Ok(add_non_datadog_simple(
                builder,
                exporter,
                agent_sampling_enabled,
            ))
        }
        #[cfg(feature = "new-relic")]
        SpanExporter::NewRelicGrpc(config) => {
            let exporter = crate::exporters::new_relic::build_grpc_span_exporter(config)?;
            Ok(add_non_datadog_simple(
                builder,
                exporter,
                agent_sampling_enabled,
            ))
        }
        #[cfg(feature = "grafana-cloud")]
        SpanExporter::GrafanaCloud(config) => {
            let exporter = crate::exporters::grafana_cloud::build_http_span_exporter(config)?;
            Ok(add_non_datadog_simple(
                builder,
                exporter,
                agent_sampling_enabled,
            ))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlp(config) => {
            let exporter = crate::exporters::datadog_otlp::build_http_span_exporter(config)?;
            let naming = DatadogSpanRenamingProcessor::new(SimpleSpanProcessor::new(exporter));
            let processor = DatadogMeasuredProcessor::new(naming);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlpGrpc(config) => {
            let exporter = crate::exporters::datadog_otlp::build_grpc_span_exporter(config)?;
            let naming = DatadogSpanRenamingProcessor::new(SimpleSpanProcessor::new(exporter));
            let processor = DatadogMeasuredProcessor::new(naming);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "datadog")]
        SpanExporter::DatadogAgent(config) => {
            let feedback = rate_table.map(|t| RateFeedbackClient::new(t.clone()));
            let exporter = crate::exporters::datadog::build_datadog_span_exporter(
                config,
                service_name,
                feedback,
            )?;
            let naming = DatadogSpanRenamingProcessor::new(SimpleSpanProcessor::new(exporter));
            let processor = DatadogMeasuredProcessor::new(naming);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "datadog")]
        SpanExporter::DatadogAgentOtlp(config) => {
            let exporter = crate::exporters::datadog_otlp::build_agent_otlp_span_exporter(config)?;
            let naming = DatadogSpanRenamingProcessor::new(SimpleSpanProcessor::new(exporter));
            let processor = DatadogMeasuredProcessor::new(naming);
            Ok(builder.with_span_processor(processor))
        }

        SpanExporter::Console(config) => {
            let exporter = apollo_opentelemetry_stdout::__private::StdoutSpanExporter::with_writer(
                config.format.into(),
                config.target.into(),
                config.use_color(),
            );
            Ok(add_non_datadog_simple(
                builder,
                exporter,
                agent_sampling_enabled,
            ))
        }
    }
}

fn add_batch_span_processor(
    #[allow(unused_variables)] builder: TracerProviderBuilder,
    config: &BatchSpanProcessorConfig,
    #[allow(unused_variables)] service_name: Option<&str>,
    agent_sampling_enabled: bool,
    #[cfg(feature = "datadog")] rate_table: Option<&std::sync::Arc<RateTable>>,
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
            Ok(add_non_datadog_processor(
                builder,
                batch_processor,
                agent_sampling_enabled,
            ))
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
            Ok(add_non_datadog_processor(
                builder,
                batch_processor,
                agent_sampling_enabled,
            ))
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
            Ok(add_non_datadog_processor(
                builder,
                batch_processor,
                agent_sampling_enabled,
            ))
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
            Ok(add_non_datadog_processor(
                builder,
                batch_processor,
                agent_sampling_enabled,
            ))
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
            Ok(add_non_datadog_processor(
                builder,
                batch_processor,
                agent_sampling_enabled,
            ))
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
            Ok(add_non_datadog_processor(
                builder,
                batch_processor,
                agent_sampling_enabled,
            ))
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
            Ok(add_non_datadog_processor(
                builder,
                batch_processor,
                agent_sampling_enabled,
            ))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlp(exporter_config) => {
            let exporter =
                crate::exporters::datadog_otlp::build_http_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::DatadogHttp,
                Some(&exporter_config.endpoint),
            );
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let naming = DatadogSpanRenamingProcessor::new(batch_processor);
            let processor = DatadogMeasuredProcessor::new(naming);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlpGrpc(exporter_config) => {
            let exporter =
                crate::exporters::datadog_otlp::build_grpc_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::DatadogGrpc,
                Some(&exporter_config.endpoint),
            );
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let naming = DatadogSpanRenamingProcessor::new(batch_processor);
            let processor = DatadogMeasuredProcessor::new(naming);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "datadog")]
        SpanExporter::DatadogAgent(exporter_config) => {
            let feedback = rate_table.map(|t| RateFeedbackClient::new(t.clone()));
            let exporter = crate::exporters::datadog::build_datadog_span_exporter(
                exporter_config,
                service_name,
                feedback,
            )?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::DatadogNative,
                Some(&exporter_config.endpoint),
            );
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let naming = DatadogSpanRenamingProcessor::new(batch_processor);
            let processor = DatadogMeasuredProcessor::new(naming);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "datadog")]
        SpanExporter::DatadogAgentOtlp(exporter_config) => {
            let exporter =
                crate::exporters::datadog_otlp::build_agent_otlp_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::DatadogAgentOtlp,
                Some(&exporter_config.endpoint),
            );
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let naming = DatadogSpanRenamingProcessor::new(batch_processor);
            let processor = DatadogMeasuredProcessor::new(naming);
            Ok(builder.with_span_processor(processor))
        }

        SpanExporter::Console(config) => {
            let exporter = apollo_opentelemetry_stdout::__private::StdoutSpanExporter::with_writer(
                config.format.into(),
                config.target.into(),
                config.use_color(),
            );
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            Ok(add_non_datadog_processor(
                builder,
                batch_processor,
                agent_sampling_enabled,
            ))
        }
    }
}

#[allow(unused_variables)]
fn add_rate_limited_span_processor(
    builder: TracerProviderBuilder,
    config: &RateLimitedSpanProcessorConfig,
    #[allow(unused_variables)] service_name: Option<&str>,
    agent_sampling_enabled: bool,
    #[cfg(feature = "datadog")] rate_table: Option<&std::sync::Arc<RateTable>>,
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
            Ok(add_non_datadog_processor(
                builder,
                rate_limited,
                agent_sampling_enabled,
            ))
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
            Ok(add_non_datadog_processor(
                builder,
                rate_limited,
                agent_sampling_enabled,
            ))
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
            Ok(add_non_datadog_processor(
                builder,
                rate_limited,
                agent_sampling_enabled,
            ))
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
            Ok(add_non_datadog_processor(
                builder,
                rate_limited,
                agent_sampling_enabled,
            ))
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
            Ok(add_non_datadog_processor(
                builder,
                rate_limited,
                agent_sampling_enabled,
            ))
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
            Ok(add_non_datadog_processor(
                builder,
                rate_limited,
                agent_sampling_enabled,
            ))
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
            Ok(add_non_datadog_processor(
                builder,
                rate_limited,
                agent_sampling_enabled,
            ))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlp(exporter_config) => {
            let exporter =
                crate::exporters::datadog_otlp::build_http_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::DatadogHttp,
                Some(&exporter_config.endpoint),
            );
            let instance_id = exporter.instance_id();
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let rate_limited = RateLimitedSpanProcessor::new(
                batch_processor,
                max_rate,
                ExporterKind::DatadogHttp,
                instance_id,
            );
            let naming = DatadogSpanRenamingProcessor::new(rate_limited);
            let processor = DatadogMeasuredProcessor::new(naming);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "datadog-otlp")]
        SpanExporter::DatadogOtlpGrpc(exporter_config) => {
            let exporter =
                crate::exporters::datadog_otlp::build_grpc_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::DatadogGrpc,
                Some(&exporter_config.endpoint),
            );
            let instance_id = exporter.instance_id();
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let rate_limited = RateLimitedSpanProcessor::new(
                batch_processor,
                max_rate,
                ExporterKind::DatadogGrpc,
                instance_id,
            );
            let naming = DatadogSpanRenamingProcessor::new(rate_limited);
            let processor = DatadogMeasuredProcessor::new(naming);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "datadog")]
        SpanExporter::DatadogAgent(exporter_config) => {
            let feedback = rate_table.map(|t| RateFeedbackClient::new(t.clone()));
            let exporter = crate::exporters::datadog::build_datadog_span_exporter(
                exporter_config,
                service_name,
                feedback,
            )?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::DatadogNative,
                Some(&exporter_config.endpoint),
            );
            let instance_id = exporter.instance_id();
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let rate_limited = RateLimitedSpanProcessor::new(
                batch_processor,
                max_rate,
                ExporterKind::DatadogNative,
                instance_id,
            );
            let naming = DatadogSpanRenamingProcessor::new(rate_limited);
            let processor = DatadogMeasuredProcessor::new(naming);
            Ok(builder.with_span_processor(processor))
        }
        #[cfg(feature = "datadog")]
        SpanExporter::DatadogAgentOtlp(exporter_config) => {
            let exporter =
                crate::exporters::datadog_otlp::build_agent_otlp_span_exporter(exporter_config)?;
            let exporter = InstrumentedSpanExporter::new(
                exporter,
                ExporterKind::DatadogAgentOtlp,
                Some(&exporter_config.endpoint),
            );
            let instance_id = exporter.instance_id();
            let batch_processor = BatchSpanProcessor::builder(exporter)
                .with_batch_config(batch_config)
                .build();
            let rate_limited = RateLimitedSpanProcessor::new(
                batch_processor,
                max_rate,
                ExporterKind::DatadogAgentOtlp,
                instance_id,
            );
            let naming = DatadogSpanRenamingProcessor::new(rate_limited);
            let processor = DatadogMeasuredProcessor::new(naming);
            Ok(builder.with_span_processor(processor))
        }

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
            Ok(add_non_datadog_processor(
                builder,
                rate_limited,
                agent_sampling_enabled,
            ))
        }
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

    #[cfg(feature = "otlp")]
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
        let result = build_tracer_provider(&config, (&config.resource).into(), builder);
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
                          console: {}
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkTracerProvider::builder();
        let result = build_tracer_provider(&config, (&config.resource).into(), builder);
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
                          console: {}
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkTracerProvider::builder();
        let result = build_tracer_provider(&config, (&config.resource).into(), builder);
        assert!(result.is_ok());
    }

    #[test]
    fn build_tracer_provider_with_simple_processor() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - simple:
                        exporter:
                          console: {}
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkTracerProvider::builder();
        let result = build_tracer_provider(&config, (&config.resource).into(), builder);
        assert!(result.is_ok());
    }

    #[test]
    fn build_tracer_provider_with_batch_processor_custom_settings() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        schedule_delay: 1000
                        max_export_batch_size: 2500
                        max_queue_size: 1024
                        exporter:
                          console: {}
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkTracerProvider::builder();
        let result = build_tracer_provider(&config, (&config.resource).into(), builder);
        assert!(result.is_ok());
    }

    #[test]
    fn build_tracer_provider_with_rate_limited_processor() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 100
                        exporter:
                          console: {}
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkTracerProvider::builder();
        let result = build_tracer_provider(&config, (&config.resource).into(), builder);
        assert!(result.is_ok());
    }

    #[test]
    fn build_tracer_provider_with_rate_limited_processor_custom_batch_settings() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 500
                        schedule_delay: 1000
                        max_export_batch_size: 2500
                        max_queue_size: 1024
                        exporter:
                          console: {}
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkTracerProvider::builder();
        let result = build_tracer_provider(&config, (&config.resource).into(), builder);
        assert!(result.is_ok());
    }

    #[cfg(feature = "otlp")]
    #[tokio::test]
    async fn build_tracer_provider_with_rate_limited_otlp_grpc() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 100
                        exporter:
                          otlp_grpc:
                            endpoint: http://localhost:4317
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkTracerProvider::builder();
        let result = build_tracer_provider(&config, (&config.resource).into(), builder);
        assert!(result.is_ok());
    }

    #[cfg(feature = "honeycomb")]
    #[tokio::test]
    async fn build_tracer_provider_with_rate_limited_honeycomb() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 100
                        exporter:
                          honeycomb_http:
                            api_key: test-key
                            endpoint: https://api.honeycomb.io
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkTracerProvider::builder();
        let result = build_tracer_provider(&config, (&config.resource).into(), builder);
        assert!(result.is_ok());
    }

    #[cfg(feature = "new-relic")]
    #[tokio::test]
    async fn build_tracer_provider_with_rate_limited_new_relic() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 100
                        exporter:
                          new_relic_http:
                            license_key: test-key
                            endpoint: https://otlp.nr-data.net:4318
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkTracerProvider::builder();
        let result = build_tracer_provider(&config, (&config.resource).into(), builder);
        assert!(result.is_ok());
    }

    #[cfg(feature = "datadog-otlp")]
    #[tokio::test]
    async fn build_tracer_provider_with_rate_limited_datadog() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - rate_limited:
                        max_rate: 100
                        exporter:
                          datadog_otlp:
                            api_key: test-key
                            endpoint: https://trace-otlp.intake.datadoghq.com/api/v0.2/traces
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkTracerProvider::builder();
        let result = build_tracer_provider(&config, (&config.resource).into(), builder);
        assert!(result.is_ok());
    }

    #[cfg(feature = "datadog")]
    #[test]
    fn duplicate_datadog_native_exporter_returns_error() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_agent: {}
                    - batch:
                        exporter:
                          datadog_agent: {}
            "},
            &Default::default(),
        )
        .unwrap();
        let builder = SdkTracerProvider::builder();
        let result = build_tracer_provider(&config, (&config.resource).into(), builder);
        assert!(
            matches!(result, Err(InitError::DuplicateDatadogNativeExporter)),
            "expected DuplicateDatadogNativeExporter, got: {:?}",
            result
        );
    }
}
