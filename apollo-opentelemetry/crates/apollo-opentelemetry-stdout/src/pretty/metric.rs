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

/// Print resource metrics in pretty format.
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
    writer.write_line(&line);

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

fn print_data_points(writer: &SharedWriter, metric: &Metric, use_color: bool) {
    match metric.data() {
        AggregatedMetrics::F64(data) => match data {
            MetricData::Gauge(gauge) => {
                for dp in gauge.data_points() {
                    let attrs: Vec<_> = dp.attributes().cloned().collect();
                    print_data_point_line(writer, &attrs, &format!("{}", dp.value()), use_color);
                }
            }
            MetricData::Sum(sum) => {
                for dp in sum.data_points() {
                    let attrs: Vec<_> = dp.attributes().cloned().collect();
                    print_data_point_line(writer, &attrs, &format!("{}", dp.value()), use_color);
                }
            }
            MetricData::Histogram(hist) => {
                for dp in hist.data_points() {
                    let attrs: Vec<_> = dp.attributes().cloned().collect();
                    let bounds: Vec<_> = dp.bounds().collect();
                    let counts: Vec<_> = dp.bucket_counts().collect();
                    let summary = format_histogram_summary(
                        dp.count(),
                        Some(dp.sum()),
                        dp.min(),
                        dp.max(),
                        &bounds,
                        &counts,
                    );
                    print_data_point_line(writer, &attrs, &summary, use_color);
                }
            }
            MetricData::ExponentialHistogram(hist) => {
                for dp in hist.data_points() {
                    let attrs: Vec<_> = dp.attributes().cloned().collect();
                    let summary = format!(
                        "count={}, sum={:.3}, min={:.3}, max={:.3}",
                        dp.count(),
                        dp.sum(),
                        dp.min().unwrap_or(0.0),
                        dp.max().unwrap_or(0.0)
                    );
                    print_data_point_line(writer, &attrs, &summary, use_color);
                }
            }
        },
        AggregatedMetrics::U64(data) => match data {
            MetricData::Gauge(gauge) => {
                for dp in gauge.data_points() {
                    let attrs: Vec<_> = dp.attributes().cloned().collect();
                    print_data_point_line(writer, &attrs, &format!("{}", dp.value()), use_color);
                }
            }
            MetricData::Sum(sum) => {
                for dp in sum.data_points() {
                    let attrs: Vec<_> = dp.attributes().cloned().collect();
                    print_data_point_line(writer, &attrs, &format!("{}", dp.value()), use_color);
                }
            }
            MetricData::Histogram(hist) => {
                for dp in hist.data_points() {
                    let attrs: Vec<_> = dp.attributes().cloned().collect();
                    let bounds: Vec<_> = dp.bounds().collect();
                    let counts: Vec<_> = dp.bucket_counts().collect();
                    let summary = format_histogram_summary(
                        dp.count(),
                        None::<f64>,
                        None,
                        None,
                        &bounds,
                        &counts,
                    );
                    print_data_point_line(writer, &attrs, &summary, use_color);
                }
            }
            MetricData::ExponentialHistogram(hist) => {
                for dp in hist.data_points() {
                    let attrs: Vec<_> = dp.attributes().cloned().collect();
                    let summary = format!("count={}", dp.count());
                    print_data_point_line(writer, &attrs, &summary, use_color);
                }
            }
        },
        AggregatedMetrics::I64(data) => match data {
            MetricData::Gauge(gauge) => {
                for dp in gauge.data_points() {
                    let attrs: Vec<_> = dp.attributes().cloned().collect();
                    print_data_point_line(writer, &attrs, &format!("{}", dp.value()), use_color);
                }
            }
            MetricData::Sum(sum) => {
                for dp in sum.data_points() {
                    let attrs: Vec<_> = dp.attributes().cloned().collect();
                    print_data_point_line(writer, &attrs, &format!("{}", dp.value()), use_color);
                }
            }
            MetricData::Histogram(hist) => {
                for dp in hist.data_points() {
                    let attrs: Vec<_> = dp.attributes().cloned().collect();
                    let bounds: Vec<_> = dp.bounds().collect();
                    let counts: Vec<_> = dp.bucket_counts().collect();
                    let summary = format_histogram_summary(
                        dp.count(),
                        None::<f64>,
                        None,
                        None,
                        &bounds,
                        &counts,
                    );
                    print_data_point_line(writer, &attrs, &summary, use_color);
                }
            }
            MetricData::ExponentialHistogram(hist) => {
                for dp in hist.data_points() {
                    let attrs: Vec<_> = dp.attributes().cloned().collect();
                    let summary = format!("count={}", dp.count());
                    print_data_point_line(writer, &attrs, &summary, use_color);
                }
            }
        },
    }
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
        format!("  • {value_str} {attrs_str}")
    };

    writer.write_line(&line);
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
    use insta::assert_snapshot;

    #[test]
    fn test_format_histogram_summary_count_only() {
        let result = format_histogram_summary(10u64, None::<f64>, None, None, &[], &[]);
        assert_snapshot!(result, @"count=10");
    }

    #[test]
    fn test_format_histogram_summary_with_sum() {
        let result = format_histogram_summary(5u64, Some(100.5), None, None, &[], &[]);
        assert_snapshot!(result, @"count=5, sum=100.5");
    }

    #[test]
    fn test_format_histogram_summary_with_min_max() {
        let result = format_histogram_summary(3u64, Some(30.0), Some(5.0), Some(15.0), &[], &[]);
        assert_snapshot!(result, @"count=3, sum=30, min=5.000, max=15.000");
    }

    #[test]
    fn test_format_histogram_summary_with_buckets() {
        let bounds = vec![10.0, 50.0, 100.0];
        let counts = vec![2, 5, 3, 1]; // 4 buckets: ≤10, ≤50, ≤100, +∞
        let result =
            format_histogram_summary(11u64, Some(500.0), Some(1.0), Some(200.0), &bounds, &counts);
        assert_snapshot!(result, @"count=11, sum=500, min=1.000, max=200.000, buckets=[≤10.000:2 ≤50.000:5 ≤100.000:3 +∞:1]");
    }

    #[test]
    fn test_format_buckets_empty() {
        assert_snapshot!(format_buckets(&[], &[]), @"");
    }

    #[test]
    fn test_format_buckets_all_zero() {
        let bounds = vec![10.0, 50.0];
        let counts = vec![0, 0, 0];
        assert_snapshot!(format_buckets(&bounds, &counts), @"");
    }

    #[test]
    fn test_format_buckets_single_bucket() {
        let bounds = vec![10.0];
        let counts = vec![5, 0]; // 5 in first bucket, 0 in overflow
        assert_snapshot!(format_buckets(&bounds, &counts), @"≤10.000:5");
    }

    #[test]
    fn test_format_buckets_overflow_bucket() {
        let bounds = vec![10.0];
        let counts = vec![0, 3]; // 0 in first bucket, 3 in overflow
        assert_snapshot!(format_buckets(&bounds, &counts), @"+∞:3");
    }

    #[test]
    fn test_format_buckets_multiple() {
        let bounds = vec![10.0, 50.0, 100.0];
        let counts = vec![2, 0, 5, 1]; // Skip empty buckets
        assert_snapshot!(format_buckets(&bounds, &counts), @"≤10.000:2 ≤100.000:5 +∞:1");
    }
}
