//! Pretty formatting for metrics.

use std::time::SystemTime;

use opentelemetry::KeyValue;
use opentelemetry_sdk::metrics::data::{
    AggregatedMetrics, Metric, MetricData, ResourceMetrics, ScopeMetrics,
};
use owo_colors::Stream::Stdout;
use owo_colors::{OwoColorize, Style};

use crate::pretty::{dimmed, format_key_values, format_system_time, styled};
use crate::writer::SharedWriter;

pub(crate) fn print_resource_metrics(
    writer: &SharedWriter,
    metrics: &ResourceMetrics,
    use_color: bool,
) {
    for scope_metrics in metrics.scope_metrics() {
        print_scope_metrics(writer, scope_metrics, use_color);
    }
}

fn print_scope_metrics(writer: &SharedWriter, scope_metrics: &ScopeMetrics, use_color: bool) {
    let scope = scope_metrics.scope();
    let scope_name = scope.name();

    for metric in scope_metrics.metrics() {
        print_metric(writer, metric, scope_name, use_color);
    }
}

fn print_metric(writer: &SharedWriter, metric: &Metric, scope_name: &str, use_color: bool) {
    let time_str = dimmed(&format_system_time(SystemTime::now()), use_color);

    let metric_name = if use_color {
        metric
            .name()
            .if_supports_color(Stdout, |s| s.bold())
            .to_string()
    } else {
        metric.name().to_string()
    };

    // Add unit if present
    let unit = metric.unit();
    let name_with_unit = if unit.is_empty() {
        metric_name
    } else {
        format!("{metric_name} ({unit})")
    };

    let (kind_str, kind_style) = get_metric_kind(metric);
    let kind_tag = format!("[{kind_str}]");
    let kind_str = styled(&kind_tag, kind_style, use_color);

    let mut info_parts = Vec::new();
    if !scope_name.is_empty() {
        info_parts.push(dimmed(scope_name, use_color));
    }
    info_parts.push(name_with_unit);
    let info_str = info_parts.join(", ");

    let line = format!("{time_str} {kind_str} {info_str}");
    writer.print_line(&line);

    // Print each data point with its attributes and value
    print_data_points(writer, metric, use_color);
}

fn get_metric_kind(metric: &Metric) -> (&'static str, Style) {
    match metric.data() {
        AggregatedMetrics::F64(data) => match data {
            MetricData::Gauge(_) => ("GAUGE", Style::new().cyan()),
            MetricData::Sum(sum) => {
                if sum.is_monotonic() {
                    ("COUNTER", Style::new().green())
                } else {
                    ("SUM", Style::new().blue())
                }
            }
            MetricData::Histogram(_) => ("HISTOGRAM", Style::new().magenta()),
            MetricData::ExponentialHistogram(_) => ("EXP_HISTOGRAM", Style::new().magenta()),
        },
        AggregatedMetrics::U64(data) => match data {
            MetricData::Gauge(_) => ("GAUGE", Style::new().cyan()),
            MetricData::Sum(sum) => {
                if sum.is_monotonic() {
                    ("COUNTER", Style::new().green())
                } else {
                    ("SUM", Style::new().blue())
                }
            }
            MetricData::Histogram(_) => ("HISTOGRAM", Style::new().magenta()),
            MetricData::ExponentialHistogram(_) => ("EXP_HISTOGRAM", Style::new().magenta()),
        },
        AggregatedMetrics::I64(data) => match data {
            MetricData::Gauge(_) => ("GAUGE", Style::new().cyan()),
            MetricData::Sum(sum) => {
                if sum.is_monotonic() {
                    ("COUNTER", Style::new().green())
                } else {
                    ("SUM", Style::new().blue())
                }
            }
            MetricData::Histogram(_) => ("HISTOGRAM", Style::new().magenta()),
            MetricData::ExponentialHistogram(_) => ("EXP_HISTOGRAM", Style::new().magenta()),
        },
    }
}

/// A formatted data point ready for printing, with attributes for sorting.
struct FormattedDataPoint {
    attrs: Vec<KeyValue>,
    value: String,
}

fn print_data_points(writer: &SharedWriter, metric: &Metric, use_color: bool) {
    let mut points = collect_data_points(metric);
    // Sort by attributes for deterministic output
    points.sort_by(|a, b| {
        format_key_values(&a.attrs, false).cmp(&format_key_values(&b.attrs, false))
    });
    for point in points {
        print_data_point_line(writer, &point.attrs, &point.value, use_color);
    }
}

fn collect_data_points(metric: &Metric) -> Vec<FormattedDataPoint> {
    let mut points = Vec::new();

    match metric.data() {
        AggregatedMetrics::F64(data) => match data {
            MetricData::Gauge(gauge) => {
                for dp in gauge.data_points() {
                    points.push(FormattedDataPoint {
                        attrs: dp.attributes().cloned().collect(),
                        value: format!("{}", dp.value()),
                    });
                }
            }
            MetricData::Sum(sum) => {
                for dp in sum.data_points() {
                    points.push(FormattedDataPoint {
                        attrs: dp.attributes().cloned().collect(),
                        value: format!("{}", dp.value()),
                    });
                }
            }
            MetricData::Histogram(hist) => {
                for dp in hist.data_points() {
                    let bounds: Vec<_> = dp.bounds().collect();
                    let counts: Vec<_> = dp.bucket_counts().collect();
                    points.push(FormattedDataPoint {
                        attrs: dp.attributes().cloned().collect(),
                        value: format_histogram_summary(
                            dp.count(),
                            Some(dp.sum()),
                            dp.min(),
                            dp.max(),
                            &bounds,
                            &counts,
                        ),
                    });
                }
            }
            MetricData::ExponentialHistogram(hist) => {
                for dp in hist.data_points() {
                    points.push(FormattedDataPoint {
                        attrs: dp.attributes().cloned().collect(),
                        value: format!(
                            "count={}, sum={:.3}, min={:.3}, max={:.3}",
                            dp.count(),
                            dp.sum(),
                            dp.min().unwrap_or(0.0),
                            dp.max().unwrap_or(0.0)
                        ),
                    });
                }
            }
        },
        AggregatedMetrics::U64(data) => match data {
            MetricData::Gauge(gauge) => {
                for dp in gauge.data_points() {
                    points.push(FormattedDataPoint {
                        attrs: dp.attributes().cloned().collect(),
                        value: format!("{}", dp.value()),
                    });
                }
            }
            MetricData::Sum(sum) => {
                for dp in sum.data_points() {
                    points.push(FormattedDataPoint {
                        attrs: dp.attributes().cloned().collect(),
                        value: format!("{}", dp.value()),
                    });
                }
            }
            MetricData::Histogram(hist) => {
                for dp in hist.data_points() {
                    let bounds: Vec<_> = dp.bounds().collect();
                    let counts: Vec<_> = dp.bucket_counts().collect();
                    points.push(FormattedDataPoint {
                        attrs: dp.attributes().cloned().collect(),
                        value: format_histogram_summary(
                            dp.count(),
                            None::<f64>,
                            None,
                            None,
                            &bounds,
                            &counts,
                        ),
                    });
                }
            }
            MetricData::ExponentialHistogram(hist) => {
                for dp in hist.data_points() {
                    points.push(FormattedDataPoint {
                        attrs: dp.attributes().cloned().collect(),
                        value: format!("count={}", dp.count()),
                    });
                }
            }
        },
        AggregatedMetrics::I64(data) => match data {
            MetricData::Gauge(gauge) => {
                for dp in gauge.data_points() {
                    points.push(FormattedDataPoint {
                        attrs: dp.attributes().cloned().collect(),
                        value: format!("{}", dp.value()),
                    });
                }
            }
            MetricData::Sum(sum) => {
                for dp in sum.data_points() {
                    points.push(FormattedDataPoint {
                        attrs: dp.attributes().cloned().collect(),
                        value: format!("{}", dp.value()),
                    });
                }
            }
            MetricData::Histogram(hist) => {
                for dp in hist.data_points() {
                    let bounds: Vec<_> = dp.bounds().collect();
                    let counts: Vec<_> = dp.bucket_counts().collect();
                    points.push(FormattedDataPoint {
                        attrs: dp.attributes().cloned().collect(),
                        value: format_histogram_summary(
                            dp.count(),
                            None::<f64>,
                            None,
                            None,
                            &bounds,
                            &counts,
                        ),
                    });
                }
            }
            MetricData::ExponentialHistogram(hist) => {
                for dp in hist.data_points() {
                    points.push(FormattedDataPoint {
                        attrs: dp.attributes().cloned().collect(),
                        value: format!("count={}", dp.count()),
                    });
                }
            }
        },
    }

    points
}

fn print_data_point_line(
    writer: &SharedWriter,
    attributes: &[KeyValue],
    value: &str,
    use_color: bool,
) {
    let attrs_str = if attributes.is_empty() {
        String::new()
    } else {
        format_key_values(attributes, use_color)
    };

    let value_str = if use_color {
        value
            .if_supports_color(Stdout, |s| s.bright_white())
            .to_string()
    } else {
        value.to_string()
    };

    let line = if attrs_str.is_empty() {
        format!("  • {value_str}")
    } else {
        format!("  • {value_str}{attrs_str}")
    };

    writer.print_line(&line);
}

fn format_histogram_summary<T: std::fmt::Display>(
    count: u64,
    sum: Option<T>,
    min: Option<f64>,
    max: Option<f64>,
    bounds: &[f64],
    bucket_counts: &[u64],
) -> String {
    let mut parts = vec![format!("count={count}")];

    if let Some(s) = sum {
        parts.push(format!("sum={s}"));
    }
    if let Some(m) = min {
        parts.push(format!("min={m:.3}"));
    }
    if let Some(m) = max {
        parts.push(format!("max={m:.3}"));
    }

    // Show bucket distribution if there are buckets
    if !bounds.is_empty() && !bucket_counts.is_empty() {
        let buckets = format_buckets(bounds, bucket_counts);
        if !buckets.is_empty() {
            parts.push(format!("buckets=[{buckets}]"));
        }
    }

    parts.join(", ")
}

fn format_buckets(bounds: &[f64], counts: &[u64]) -> String {
    // Only show non-empty buckets to keep output readable
    let mut bucket_strs = Vec::new();

    for (i, &count) in counts.iter().enumerate() {
        if count == 0 {
            continue;
        }

        let bucket_str = if i == 0 {
            format!("≤{:.3}:{count}", bounds.first().unwrap_or(&0.0))
        } else if i < bounds.len() {
            format!("≤{:.3}:{count}", bounds[i])
        } else {
            format!("+∞:{count}")
        };
        bucket_strs.push(bucket_str);
    }

    bucket_strs.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{create_test_writer, get_output};
    use insta::assert_snapshot;
    use opentelemetry::KeyValue;
    use opentelemetry::metrics::MeterProvider;
    use opentelemetry_sdk::metrics::{InMemoryMetricExporter, PeriodicReader, SdkMeterProvider};
    use std::time::Duration;

    fn create_meter_provider_with_exporter() -> (SdkMeterProvider, InMemoryMetricExporter) {
        let exporter = InMemoryMetricExporter::default();
        let reader = PeriodicReader::builder(exporter.clone())
            .with_interval(Duration::from_millis(100))
            .build();
        let provider = SdkMeterProvider::builder().with_reader(reader).build();
        (provider, exporter)
    }

    #[test]
    fn print_all_metric_types() {
        let (provider, exporter) = create_meter_provider_with_exporter();
        let meter = provider.meter("my-service");

        // U64 Counter (monotonic) with multiple data points
        let counter = meter.u64_counter("http.requests").build();
        counter.add(42, &[KeyValue::new("method", "GET")]);
        counter.add(10, &[KeyValue::new("method", "POST")]);

        // F64 Counter
        let f64_counter = meter.f64_counter("bytes.sent").build();
        f64_counter.add(1024.5, &[]);

        // I64 UpDownCounter (non-monotonic -> SUM)
        let updown = meter.i64_up_down_counter("connections.active").build();
        updown.add(5, &[KeyValue::new("pool", "main")]);

        // F64 UpDownCounter (non-monotonic -> SUM)
        let f64_updown = meter.f64_up_down_counter("balance").build();
        f64_updown.add(100.5, &[]);

        // U64 Gauge
        let u64_gauge = meter.u64_gauge("memory.bytes").build();
        u64_gauge.record(1024, &[]);

        // I64 Gauge
        let i64_gauge = meter.i64_gauge("queue.depth").build();
        i64_gauge.record(42, &[KeyValue::new("queue", "main")]);

        // F64 Gauge with unit
        let f64_gauge = meter.f64_gauge("temperature").with_unit("celsius").build();
        f64_gauge.record(23.5, &[KeyValue::new("location", "office")]);

        // F64 Histogram
        let histogram = meter
            .f64_histogram("request.duration")
            .with_unit("ms")
            .build();
        histogram.record(5.0, &[]);
        histogram.record(15.0, &[]);
        histogram.record(150.0, &[]);

        provider.force_flush().unwrap();

        let metrics = exporter.get_finished_metrics().unwrap();
        let (writer, buffer) = create_test_writer();
        for rm in &metrics {
            print_resource_metrics(&writer, rm, false);
        }

        // Data points are sorted by attributes for deterministic output
        assert_snapshot!(get_output(&buffer), @r"
        [COUNTER] my-service, http.requests
         • 42, method=GET
         • 10, method=POST
        [COUNTER] my-service, bytes.sent
         • 1024.5
        [SUM] my-service, connections.active
         • 5, pool=main
        [SUM] my-service, balance
         • 100.5
        [GAUGE] my-service, memory.bytes
         • 1024
        [GAUGE] my-service, queue.depth
         • 42, queue=main
        [GAUGE] my-service, temperature (celsius)
         • 23.5, location=office
        [HISTOGRAM] my-service, request.duration (ms)
         • count=3, sum=170, min=5.000, max=150.000, buckets=[≤5.000:1 ≤25.000:1 ≤250.000:1]
        ");
    }

    #[test]
    fn print_metrics_with_empty_scope() {
        let (provider, exporter) = create_meter_provider_with_exporter();
        // Empty scope name
        let meter = provider.meter("");

        let counter = meter.u64_counter("simple.counter").build();
        counter.add(1, &[]);

        provider.force_flush().unwrap();

        let metrics = exporter.get_finished_metrics().unwrap();
        let (writer, buffer) = create_test_writer();
        for rm in &metrics {
            print_resource_metrics(&writer, rm, false);
        }

        // Empty scope name should not appear in output
        let output = get_output(&buffer);
        assert!(output.contains("[COUNTER] simple.counter"));
        assert!(!output.contains(", ,"));
    }

    #[test]
    fn print_histogram_with_empty_buckets() {
        let (provider, exporter) = create_meter_provider_with_exporter();
        let meter = provider.meter("test");

        // Record a single value that only falls into one bucket
        let histogram = meter.f64_histogram("single.bucket").build();
        histogram.record(1.0, &[]);

        provider.force_flush().unwrap();

        let metrics = exporter.get_finished_metrics().unwrap();
        let (writer, buffer) = create_test_writer();
        for rm in &metrics {
            print_resource_metrics(&writer, rm, false);
        }

        let output = get_output(&buffer);
        assert!(output.contains("[HISTOGRAM]"));
        assert!(output.contains("count=1"));
    }

    #[test]
    fn format_histogram_summary_without_optional_fields() {
        // Test histogram formatting with no sum/min/max
        let result = format_histogram_summary::<f64>(5, None, None, None, &[], &[]);
        assert_eq!(result, "count=5");
    }

    #[test]
    fn format_histogram_summary_with_all_fields() {
        let bounds = vec![1.0, 5.0, 10.0];
        let counts = vec![1, 2, 3, 1];
        let result =
            format_histogram_summary(7, Some(25.5), Some(0.5), Some(15.0), &bounds, &counts);
        assert!(result.contains("count=7"));
        assert!(result.contains("sum=25.5"));
        assert!(result.contains("min=0.500"));
        assert!(result.contains("max=15.000"));
        assert!(result.contains("buckets="));
    }

    #[test]
    fn format_buckets_skips_empty() {
        let bounds = vec![1.0, 5.0, 10.0];
        let counts = vec![0, 2, 0, 1]; // First and third buckets empty
        let result = format_buckets(&bounds, &counts);
        assert_eq!(result, "≤5.000:2 +∞:1");
    }

    #[test]
    fn format_buckets_first_bucket() {
        let bounds = vec![1.0, 5.0];
        let counts = vec![3, 0, 0];
        let result = format_buckets(&bounds, &counts);
        assert_eq!(result, "≤1.000:3");
    }
}
