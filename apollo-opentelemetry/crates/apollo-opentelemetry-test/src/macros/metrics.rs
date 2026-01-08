//! Metric assertion and snapshot macros.

/// Asserts that a metric with the given name exists in the context.
///
/// # Example
///
/// ```
/// use apollo_opentelemetry_test::{TelemetryContext, assert_metric};
/// use opentelemetry::metrics::MeterProvider;
///
/// let ctx = TelemetryContext::new();
///
/// let provider = opentelemetry::global::meter_provider();
/// let meter = provider.meter("test");
/// let counter = meter.u64_counter("requests").build();
/// counter.add(1, &[]);
///
/// assert_metric!(ctx, "requests");
/// ```
#[macro_export]
macro_rules! assert_metric {
    ($ctx:expr, $name:expr) => {{
        let resource_metrics = $ctx.metrics();
        let has_match = resource_metrics.iter().any(|rm| {
            rm.scope_metrics().any(|sm| {
                sm.metrics().any(|m| m.name() == $name)
            })
        });
        assert!(
            has_match,
            "expected metric {:?} not found",
            $name
        );
    }};
    ($ctx:expr, $name:expr, $($key:expr => $value:expr),+ $(,)?) => {{
        use opentelemetry_sdk::metrics::data::AggregatedMetrics;
        use $crate::private::AttributeMatcher;

        let resource_metrics = $ctx.metrics();
        let has_match = resource_metrics.iter().any(|rm| {
            rm.scope_metrics().any(|sm| {
                sm.metrics().any(|m| {
                    if m.name() != $name {
                        return false;
                    }
                    match m.data() {
                        AggregatedMetrics::F64(data) => {
                            $crate::__internal_check_metric_data!(data, $($key => $value),+)
                        }
                        AggregatedMetrics::U64(data) => {
                            $crate::__internal_check_metric_data!(data, $($key => $value),+)
                        }
                        AggregatedMetrics::I64(data) => {
                            $crate::__internal_check_metric_data!(data, $($key => $value),+)
                        }
                    }
                })
            })
        });

        if !has_match {
            // Find the metric by name to provide detailed mismatch info
            let mut found_metric = false;
            let mut mismatches = Vec::new();

            for rm in resource_metrics.iter() {
                for sm in rm.scope_metrics() {
                    for m in sm.metrics() {
                        if m.name() == $name {
                            found_metric = true;
                            // Collect all attributes from all data points
                            let attrs: Vec<opentelemetry::KeyValue> = match m.data() {
                                AggregatedMetrics::F64(data) => {
                                    $crate::__internal_collect_metric_attrs!(data)
                                }
                                AggregatedMetrics::U64(data) => {
                                    $crate::__internal_collect_metric_attrs!(data)
                                }
                                AggregatedMetrics::I64(data) => {
                                    $crate::__internal_collect_metric_attrs!(data)
                                }
                            };

                            $(
                                if let Some(kv) = attrs.iter().find(|kv| kv.key.as_str() == $key) {
                                    if !$value.matches_value(&kv.value) {
                                        mismatches.push(format!(
                                            "  {}: expected {} with value {:?}, got {}",
                                            $key,
                                            $value.expected_type(),
                                            $value,
                                            $crate::private::describe_value(&kv.value)
                                        ));
                                    }
                                } else {
                                    mismatches.push(format!("  {}: attribute not found", $key));
                                }
                            )+
                        }
                    }
                }
            }

            if found_metric && !mismatches.is_empty() {
                mismatches.sort();
                mismatches.dedup();
                panic!(
                    "metric {:?} found but attribute mismatch:\n{}",
                    $name,
                    mismatches.join("\n")
                );
            }

            panic!(
                "expected metric {:?} with specified attributes not found",
                $name
            );
        }
    }};
}

#[doc(hidden)]
#[macro_export]
macro_rules! __internal_collect_metric_attrs {
    ($data:expr) => {{
        use opentelemetry_sdk::metrics::data::MetricData;
        match $data {
            MetricData::Sum(sum) => sum
                .data_points()
                .flat_map(|dp| dp.attributes().cloned())
                .collect(),
            MetricData::Gauge(gauge) => gauge
                .data_points()
                .flat_map(|dp| dp.attributes().cloned())
                .collect(),
            MetricData::Histogram(histogram) => histogram
                .data_points()
                .flat_map(|dp| dp.attributes().cloned())
                .collect(),
            MetricData::ExponentialHistogram(_) => Vec::new(),
        }
    }};
}

#[doc(hidden)]
#[macro_export]
macro_rules! __internal_check_metric_data {
    ($data:expr, $($key:expr => $value:expr),+) => {{
        use opentelemetry_sdk::metrics::data::MetricData;
        use $crate::private::AttributeMatcher;
        match $data {
            MetricData::Sum(sum) => {
                sum.data_points().any(|dp| {
                    $(dp.attributes().any(|kv| kv.key.as_str() == $key && $value.matches_value(&kv.value)) &&)+ true
                })
            }
            MetricData::Gauge(gauge) => {
                gauge.data_points().any(|dp| {
                    $(dp.attributes().any(|kv| kv.key.as_str() == $key && $value.matches_value(&kv.value)) &&)+ true
                })
            }
            MetricData::Histogram(histogram) => {
                histogram.data_points().any(|dp| {
                    $(dp.attributes().any(|kv| kv.key.as_str() == $key && $value.matches_value(&kv.value)) &&)+ true
                })
            }
            MetricData::ExponentialHistogram(_) => false,
        }
    }};
}

/// Asserts metrics from the context against a file snapshot.
///
/// The snapshot name is automatically derived from the test function name.
/// Use this in `#[test]` functions to generate snapshot files for review.
#[macro_export]
macro_rules! assert_metrics_snapshot {
    ($ctx:expr) => {{
        fn f() {}
        fn type_name_of<T>(_: T) -> &'static str {
            std::any::type_name::<T>()
        }
        let name = type_name_of(f);
        let name = &name[..name.len() - 3];
        let name = name.rsplit("::").next().unwrap_or(name);
        let mut serializable: Vec<$crate::private::Metric> = $ctx
            .metrics()
            .iter()
            .flat_map(|rm| $crate::private::ResourceMetrics::from(rm).metrics)
            .collect();
        serializable.sort_by(|a, b| a.name.cmp(&b.name));
        $crate::insta::assert_yaml_snapshot!(name, serializable);
    }};
    ($name:expr, $ctx:expr) => {{
        let mut serializable: Vec<$crate::private::Metric> = $ctx
            .metrics()
            .iter()
            .flat_map(|rm| $crate::private::ResourceMetrics::from(rm).metrics)
            .collect();
        serializable.sort_by(|a, b| a.name.cmp(&b.name));
        $crate::insta::assert_yaml_snapshot!($name, serializable);
    }};
}

/// Asserts metrics from the context against an inline snapshot.
///
/// # Example
///
/// ```
/// use apollo_opentelemetry_test::{TelemetryContext, assert_metrics_snapshot_inline};
/// use opentelemetry::metrics::MeterProvider;
///
/// let ctx = TelemetryContext::new();
///
/// let provider = opentelemetry::global::meter_provider();
/// let meter = provider.meter("test");
/// let counter = meter.u64_counter("requests").build();
/// counter.add(1, &[]);
///
/// assert_metrics_snapshot_inline!(ctx, @r"
/// - name: requests
///   data:
///     type: Sum
///     data_points:
///       - value: 1
///     is_monotonic: true
///     temporality: Cumulative
/// ");
/// ```
#[macro_export]
macro_rules! assert_metrics_snapshot_inline {
    ($ctx:expr, @$snapshot:literal) => {{
        let mut serializable: Vec<$crate::private::Metric> = $ctx
            .metrics()
            .iter()
            .flat_map(|rm| $crate::private::ResourceMetrics::from(rm).metrics)
            .collect();
        serializable.sort_by(|a, b| a.name.cmp(&b.name));
        $crate::insta::assert_yaml_snapshot!(serializable, @$snapshot);
    }};
}
