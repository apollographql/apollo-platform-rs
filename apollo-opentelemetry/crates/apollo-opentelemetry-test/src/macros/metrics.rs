//! Metric assertion and snapshot macros.

use opentelemetry::KeyValue;
use opentelemetry_sdk::metrics::data::{AggregatedMetrics, MetricData, ResourceMetrics};

use super::value_match::describe_value;
use super::{ExpectedAttr, format_attr_not_found, format_type_mismatch};

/// Checks if a metric with the given name exists.
pub fn find_metric_by_name(metrics: &[ResourceMetrics], name: &str) -> bool {
    metrics.iter().any(|rm| {
        rm.scope_metrics()
            .any(|sm| sm.metrics().any(|m| m.name() == name))
    })
}

/// Collects all attributes from a metric's data points.
fn collect_metric_attrs<T>(data: &MetricData<T>) -> Vec<KeyValue> {
    match data {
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
}

/// Checks if any data point has all the expected attributes.
fn metric_data_attrs_match<T>(data: &MetricData<T>, attrs: &[ExpectedAttr<'_>]) -> bool {
    let check_dp_attrs = |dp_attrs: &mut dyn Iterator<Item = &KeyValue>| {
        let dp_attrs: Vec<_> = dp_attrs.collect();
        attrs.iter().all(|expected| {
            dp_attrs.iter().any(|kv| {
                kv.key.as_str() == expected.key && expected.value.matches_value(&kv.value)
            })
        })
    };

    match data {
        MetricData::Sum(sum) => sum
            .data_points()
            .any(|dp| check_dp_attrs(&mut dp.attributes())),
        MetricData::Gauge(gauge) => gauge
            .data_points()
            .any(|dp| check_dp_attrs(&mut dp.attributes())),
        MetricData::Histogram(histogram) => histogram
            .data_points()
            .any(|dp| check_dp_attrs(&mut dp.attributes())),
        MetricData::ExponentialHistogram(_) => false,
    }
}

/// Checks if a metric with the given name has matching attributes.
fn metric_with_attrs_exists(
    metrics: &[ResourceMetrics],
    name: &str,
    attrs: &[ExpectedAttr<'_>],
) -> bool {
    metrics.iter().any(|rm| {
        rm.scope_metrics().any(|sm| {
            sm.metrics().any(|m| {
                if m.name() != name {
                    return false;
                }
                match m.data() {
                    AggregatedMetrics::F64(data) => metric_data_attrs_match(data, attrs),
                    AggregatedMetrics::U64(data) => metric_data_attrs_match(data, attrs),
                    AggregatedMetrics::I64(data) => metric_data_attrs_match(data, attrs),
                }
            })
        })
    })
}

/// Collects attribute mismatches for a metric.
fn collect_metric_attr_mismatches(
    metrics: &[ResourceMetrics],
    name: &str,
    attrs: &[ExpectedAttr<'_>],
) -> (bool, Vec<String>) {
    let mut found_metric = false;
    let mut mismatches = Vec::new();

    for rm in metrics.iter() {
        for sm in rm.scope_metrics() {
            for m in sm.metrics() {
                if m.name() == name {
                    found_metric = true;
                    let metric_attrs: Vec<KeyValue> = match m.data() {
                        AggregatedMetrics::F64(data) => collect_metric_attrs(data),
                        AggregatedMetrics::U64(data) => collect_metric_attrs(data),
                        AggregatedMetrics::I64(data) => collect_metric_attrs(data),
                    };

                    for expected in attrs {
                        if let Some(kv) = metric_attrs
                            .iter()
                            .find(|kv| kv.key.as_str() == expected.key)
                        {
                            if !expected.value.matches_value(&kv.value) {
                                mismatches.push(format_type_mismatch(
                                    expected.key,
                                    expected.value.expected_type(),
                                    &expected.value,
                                    &describe_value(&kv.value),
                                ));
                            }
                        } else {
                            mismatches.push(format_attr_not_found(expected.key));
                        }
                    }
                }
            }
        }
    }

    mismatches.sort();
    mismatches.dedup();
    (found_metric, mismatches)
}

/// Asserts a metric exists with the given name and optional attributes.
pub fn assert_metric_with_attrs(
    metrics: &[ResourceMetrics],
    name: &str,
    attrs: &[ExpectedAttr<'_>],
) {
    // Fast path for no attributes
    if attrs.is_empty() {
        if find_metric_by_name(metrics, name) {
            return;
        }
        panic!("expected metric {:?} not found", name);
    }

    // Check with attributes
    if metric_with_attrs_exists(metrics, name, attrs) {
        return;
    }

    // Not found - provide detailed error
    let (found_metric, mismatches) = collect_metric_attr_mismatches(metrics, name, attrs);

    if found_metric && !mismatches.is_empty() {
        panic!(
            "metric {:?} found but attribute mismatch:\n{}",
            name,
            mismatches.join("\n")
        );
    }

    panic!(
        "expected metric {:?} with specified attributes not found",
        name
    );
}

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
        $crate::private::assert_metric_with_attrs(&$ctx.metrics(), $name, &[]);
    }};
    ($ctx:expr, $name:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::private::{ExpectedAttr, AttributeMatcher};
        let attrs: &[ExpectedAttr<'_>] = &[$(ExpectedAttr { key: $key, value: &$value as &dyn AttributeMatcher }),+];
        $crate::private::assert_metric_with_attrs(&$ctx.metrics(), $name, attrs);
    }};
}

/// Asserts metrics from the context against a snapshot.
///
/// # Examples
///
/// File snapshot (auto-named from test function):
///
/// ```no_run
/// use apollo_opentelemetry_test::{TelemetryContext, assert_metrics_snapshot};
/// use opentelemetry::metrics::MeterProvider;
///
/// let ctx = TelemetryContext::new();
/// let provider = opentelemetry::global::meter_provider();
/// let meter = provider.meter("test");
/// let counter = meter.u64_counter("requests").build();
/// counter.add(1, &[]);
///
/// assert_metrics_snapshot!(ctx);
/// ```
///
/// File snapshot with explicit name:
///
/// ```no_run
/// use apollo_opentelemetry_test::{TelemetryContext, assert_metrics_snapshot};
/// use opentelemetry::metrics::MeterProvider;
///
/// let ctx = TelemetryContext::new();
/// let provider = opentelemetry::global::meter_provider();
/// let meter = provider.meter("test");
/// let counter = meter.u64_counter("requests").build();
/// counter.add(1, &[]);
///
/// assert_metrics_snapshot!("my_snapshot_name", ctx);
/// ```
///
/// Inline snapshot:
///
/// ```
/// use apollo_opentelemetry_test::{TelemetryContext, assert_metrics_snapshot};
/// use opentelemetry::metrics::MeterProvider;
///
/// let ctx = TelemetryContext::new();
/// let provider = opentelemetry::global::meter_provider();
/// let meter = provider.meter("test");
/// let counter = meter.u64_counter("requests").build();
/// counter.add(1, &[]);
///
/// assert_metrics_snapshot!(ctx, @r"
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
macro_rules! assert_metrics_snapshot {
    // Inline snapshot
    ($ctx:expr, @$snapshot:literal) => {{
        let mut serializable: Vec<$crate::private::Metric> = $ctx
            .metrics()
            .iter()
            .flat_map(|rm| $crate::private::ResourceMetrics::from(rm).metrics)
            .collect();
        serializable.sort_by(|a, b| a.name.cmp(&b.name));
        $crate::insta::assert_yaml_snapshot!(serializable, @$snapshot);
    }};
    // Named file snapshot
    ($name:expr, $ctx:expr) => {{
        let mut serializable: Vec<$crate::private::Metric> = $ctx
            .metrics()
            .iter()
            .flat_map(|rm| $crate::private::ResourceMetrics::from(rm).metrics)
            .collect();
        serializable.sort_by(|a, b| a.name.cmp(&b.name));
        $crate::insta::assert_yaml_snapshot!($name, serializable);
    }};
    // Auto-named file snapshot (derives name from test function)
    ($ctx:expr) => {{
        let mut serializable: Vec<$crate::private::Metric> = $ctx
            .metrics()
            .iter()
            .flat_map(|rm| $crate::private::ResourceMetrics::from(rm).metrics)
            .collect();
        serializable.sort_by(|a, b| a.name.cmp(&b.name));
        let name = $crate::stdext::function_name!().rsplit("::").next().unwrap();
        $crate::insta::assert_yaml_snapshot!(name, serializable);
    }};
}
