//! Meter provider builder.
//!
//! See the [OpenTelemetry Metrics SDK specification](https://opentelemetry.io/docs/specs/otel/metrics/sdk/)
//! for details.

use std::time::Duration;

use opentelemetry_sdk::Resource;
use opentelemetry_sdk::metrics::{
    Aggregation, Instrument, MeterProviderBuilder, PeriodicReader, SdkMeterProvider, Stream,
};

use crate::InitError;
use crate::config::{CardinalityLimitsConfig, MetricExporter, MetricReader, OpenTelemetryConfig};
#[cfg(feature = "otlp")]
use crate::config::exporters::DefaultHistogramAggregation;

/// Build a MeterProvider from configuration.
pub(crate) fn build_meter_provider(
    config: &OpenTelemetryConfig,
    resource: Resource,
    mut builder: MeterProviderBuilder,
) -> Result<SdkMeterProvider, InitError> {
    builder = builder.with_resource(resource);

    for reader_config in &config.meter_provider.readers {
        builder = add_metric_reader(builder, reader_config)?;
    }

    // User-defined views are registered first so they take priority over reader defaults.
    for view_config in &config.meter_provider.views {
        builder = builder.with_view(view_config.to_view());
    }

    // Reader-level defaults (default histogram aggregation, cardinality limits) are registered
    // after user views so they only apply to instruments not covered by an explicit view.
    for reader_config in &config.meter_provider.readers {
        builder = add_reader_default_views(builder, reader_config);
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

        MetricExporter::Console(config) => {
            let exporter =
                apollo_opentelemetry_stdout::__private::StdoutMetricExporter::with_writer(
                    config.format.into(),
                    config.target.into(),
                    config.use_color(),
                );
            let reader = PeriodicReader::builder(exporter)
                .with_interval(interval)
                .build();
            Ok(builder.with_reader(reader))
        }
    }
}

/// Applies reader-level default views (histogram aggregation and cardinality limits) to
/// `builder`. These are registered after user-defined views so user views take priority.
fn add_reader_default_views(
    builder: MeterProviderBuilder,
    reader: &MetricReader,
) -> MeterProviderBuilder {
    use opentelemetry_sdk::metrics::InstrumentKind;

    let cardinality_limits = match reader {
        MetricReader::Periodic(p) => p.cardinality_limits,
        MetricReader::Pull(p) => p.cardinality_limits,
    };

    #[cfg(feature = "otlp")]
    let histogram_agg: Option<DefaultHistogramAggregation> = {
        let exporter = match reader {
            MetricReader::Periodic(p) => &p.exporter,
            MetricReader::Pull(p) => &p.exporter,
        };
        match exporter {
            MetricExporter::OtlpHttp(c) => Some(c.default_histogram_aggregation),
            MetricExporter::OtlpGrpc(c) => Some(c.default_histogram_aggregation),
            _ => None,
        }
    };
    #[cfg(not(feature = "otlp"))]
    let histogram_agg: Option<DefaultHistogramAggregation> = None;

    let use_base2 = matches!(
        histogram_agg,
        Some(DefaultHistogramAggregation::Base2ExponentialBucketHistogram)
    );
    let has_cardinality = cardinality_limits.map(|l| !l.is_all_default()).unwrap_or(false);

    if !use_base2 && !has_cardinality {
        return builder;
    }

    let view = move |instrument: &Instrument| {
        let mut b = Stream::builder();
        let mut changed = false;

        if let Some(limits) = cardinality_limits {
            let limit = cardinality_for_kind(limits, instrument.kind());
            if limit != 2000 {
                b = b.with_cardinality_limit(limit);
                changed = true;
            }
        }

        if use_base2 && instrument.kind() == InstrumentKind::Histogram {
            b = b.with_aggregation(Aggregation::Base2ExponentialHistogram {
                max_size: 160,
                max_scale: 20,
                record_min_max: true,
            });
            changed = true;
        }

        if changed {
            Some(b.build().expect("valid stream configuration"))
        } else {
            None
        }
    };

    builder.with_view(view)
}

fn cardinality_for_kind(limits: CardinalityLimitsConfig, kind: opentelemetry_sdk::metrics::InstrumentKind) -> usize {
    use opentelemetry_sdk::metrics::InstrumentKind;
    match kind {
        InstrumentKind::Counter => limits.counter.unwrap_or(limits.default),
        InstrumentKind::Gauge => limits.gauge.unwrap_or(limits.default),
        InstrumentKind::Histogram => limits.histogram.unwrap_or(limits.default),
        InstrumentKind::ObservableCounter => limits.observable_counter.unwrap_or(limits.default),
        InstrumentKind::ObservableGauge => limits.observable_gauge.unwrap_or(limits.default),
        InstrumentKind::ObservableUpDownCounter => {
            limits.observable_up_down_counter.unwrap_or(limits.default)
        }
        InstrumentKind::UpDownCounter => limits.up_down_counter.unwrap_or(limits.default),
    }
}

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;
    use opentelemetry_sdk::metrics::SdkMeterProvider;

    use super::*;

    #[cfg(feature = "otlp")]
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
        let result = build_meter_provider(&config, (&config.resource).into(), builder);
        assert!(result.is_ok());
    }

    #[cfg(feature = "otlp")]
    #[test]
    fn build_meter_provider_with_otlp_http_temporality_and_histogram() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                meter_provider:
                  readers:
                    - periodic:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
                            temporality_preference: cumulative
                            default_histogram_aggregation: base2_exponential_bucket_histogram
                        interval: 60000
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkMeterProvider::builder();
        let result = build_meter_provider(&config, (&config.resource).into(), builder);
        assert!(result.is_ok());
    }

    #[cfg(feature = "otlp")]
    #[test]
    fn parse_otlp_grpc_with_temporality_delta() {
        use crate::config::exporters::{DefaultHistogramAggregation, TemporalityPreference};

        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                meter_provider:
                  readers:
                    - periodic:
                        exporter:
                          otlp_grpc:
                            endpoint: http://localhost:4317
                            temporality_preference: delta
                            default_histogram_aggregation: base2_exponential_bucket_histogram
                        interval: 60000
            "},
            &Default::default(),
        )
        .unwrap();

        let MetricReader::Periodic(periodic) = &config.meter_provider.readers[0] else {
            panic!("Expected Periodic reader");
        };
        let MetricExporter::OtlpGrpc(otlp_config) = &periodic.exporter else {
            panic!("Expected OtlpGrpc exporter");
        };
        assert_eq!(otlp_config.temporality_preference, TemporalityPreference::Delta);
        assert_eq!(
            otlp_config.default_histogram_aggregation,
            DefaultHistogramAggregation::Base2ExponentialBucketHistogram
        );
    }

    #[test]
    fn build_meter_provider_with_cardinality_limits() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                meter_provider:
                  readers:
                    - periodic:
                        exporter:
                          console: {}
                        interval: 60000
                        cardinality_limits:
                          default: 500
                          histogram: 100
            "},
            &Default::default(),
        )
        .unwrap();

        let MetricReader::Periodic(periodic) = &config.meter_provider.readers[0] else {
            panic!("Expected Periodic reader");
        };
        let limits = periodic.cardinality_limits.unwrap();
        assert_eq!(limits.default, 500);
        assert_eq!(limits.histogram, Some(100));
        assert_eq!(limits.counter, None);

        let builder = SdkMeterProvider::builder();
        let result = build_meter_provider(&config, (&config.resource).into(), builder);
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
                          console: {}
                        interval: 60000
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkMeterProvider::builder();
        let result = build_meter_provider(&config, (&config.resource).into(), builder);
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
                          console: {}
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkMeterProvider::builder();
        let result = build_meter_provider(&config, (&config.resource).into(), builder);
        assert!(result.is_ok());
    }

    #[test]
    fn build_meter_provider_with_view_drop() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                meter_provider:
                  readers:
                    - periodic:
                        exporter:
                          console: {}
                        interval: 60000
                  views:
                    - selector:
                        instrument_name: 'internal.*'
                      stream:
                        aggregation: drop
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkMeterProvider::builder();
        let result = build_meter_provider(&config, (&config.resource).into(), builder);
        assert!(result.is_ok());
    }

    #[test]
    fn build_meter_provider_with_view_rename() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                meter_provider:
                  readers:
                    - periodic:
                        exporter:
                          console: {}
                        interval: 60000
                  views:
                    - selector:
                        instrument_name: 'old.metric.name'
                      stream:
                        name: 'new.metric.name'
                        description: 'Updated description'
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkMeterProvider::builder();
        let result = build_meter_provider(&config, (&config.resource).into(), builder);
        assert!(result.is_ok());
    }

    #[test]
    fn build_meter_provider_with_view_histogram_buckets() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                meter_provider:
                  readers:
                    - periodic:
                        exporter:
                          console: {}
                        interval: 60000
                  views:
                    - selector:
                        instrument_name: 'http.request.duration'
                        instrument_type: histogram
                      stream:
                        aggregation:
                          explicit_bucket_histogram:
                            boundaries: [0.001, 0.005, 0.01, 0.05, 0.1, 0.5, 1.0, 5.0, 10.0]
                            record_min_max: true
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkMeterProvider::builder();
        let result = build_meter_provider(&config, (&config.resource).into(), builder);
        assert!(result.is_ok());
    }

    #[test]
    fn build_meter_provider_with_multiple_views() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                meter_provider:
                  readers:
                    - periodic:
                        exporter:
                          console: {}
                        interval: 60000
                  views:
                    - selector:
                        instrument_name: 'debug.*'
                      stream:
                        aggregation: drop
                    - selector:
                        instrument_name: 'http.*'
                      stream:
                        attribute_keys:
                          included:
                            - method
                            - status_code
                    - selector:
                        meter_name: 'my.library'
                      stream:
                        aggregation: sum
            "},
            &Default::default(),
        )
        .unwrap();

        let builder = SdkMeterProvider::builder();
        let result = build_meter_provider(&config, (&config.resource).into(), builder);
        assert!(result.is_ok());
    }
}
