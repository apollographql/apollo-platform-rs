//! Metric assertion and snapshot macros.

use opentelemetry::KeyValue;
use opentelemetry_sdk::metrics::data::{AggregatedMetrics, Metric, MetricData, ResourceMetrics};

use super::value_match::{describe_value, AggregatedValue, MatchMetricValue};
use super::{format_attr_not_found, format_type_mismatch, ExpectedAttr};

/// Iterate over all the metrics that were recorded.
fn all_metrics(metrics: &[ResourceMetrics]) -> impl Iterator<Item = &Metric> {
    metrics
        .iter()
        .flat_map(|resource_metrics| resource_metrics.scope_metrics())
        .flat_map(|scope_metrics| scope_metrics.metrics())
}
/// Iterate over all the metrics that were recorded with a given name.
fn named_metrics<'a>(
    metrics: &'a [ResourceMetrics],
    name: &'a str,
) -> impl Iterator<Item = &'a Metric> {
    all_metrics(metrics).filter(move |metric| metric.name() == name)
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

/// Checks if any data point has all the expected attributes, and if so, if its value matches.
///
/// Returns:
/// - `Ok(false)` if no data point matches the attributes
/// - `Err(message)` if a data point matches the attributes, but the value is wrong
/// - `Ok(true)` if a data point matches the attributes and has the correct value
fn metric_data_attrs_match<Actual>(
    data: &MetricData<Actual>,
    attrs: &[ExpectedAttr<'_>],
    value: Option<MatchMetricValue<'_>>,
) -> Result<bool, String>
where
    Actual: AggregatedValue + Copy,
{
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
            .find(|dp| check_dp_attrs(&mut dp.attributes()))
            // If we don't have a value matcher, map `Some(x)` -> `Some(Ok(()))`
            .map(|dp| value.map_or(Ok(()), |v| v.match_sum(dp)))
            .transpose()
            .map(|option| option.is_some()),
        MetricData::Gauge(gauge) => gauge
            .data_points()
            .find(|dp| check_dp_attrs(&mut dp.attributes()))
            .map(|dp| value.map_or(Ok(()), |v| v.match_gauge(dp)))
            .transpose()
            .map(|option| option.is_some()),
        MetricData::Histogram(histogram) => histogram
            .data_points()
            .find(|dp| check_dp_attrs(&mut dp.attributes()))
            .map(|dp| value.map_or(Ok(()), |v| v.match_histogram(dp)))
            .transpose()
            .map(|option| option.is_some()),
        MetricData::ExponentialHistogram(_) => Ok(false),
    }
}

/// Collects attribute mismatches for a metric.
fn collect_metric_attr_mismatches(
    metrics: &[ResourceMetrics],
    name: &str,
    attrs: &[ExpectedAttr<'_>],
) -> (bool, Vec<String>) {
    let mut found_metric = false;
    let mut mismatches = Vec::new();

    for m in named_metrics(metrics, name) {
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

    mismatches.sort();
    mismatches.dedup();
    (found_metric, mismatches)
}

/// Asserts a metric exists with the given name and optional attributes.
pub fn assert_metric(
    metrics: &[ResourceMetrics],
    name: &str,
    value: Option<MatchMetricValue<'_>>,
    attrs: &[ExpectedAttr<'_>],
) {
    for m in named_metrics(metrics, name) {
        let result = match m.data() {
            AggregatedMetrics::F64(data) => metric_data_attrs_match(data, attrs, value),
            AggregatedMetrics::U64(data) => metric_data_attrs_match(data, attrs, value),
            AggregatedMetrics::I64(data) => metric_data_attrs_match(data, attrs, value),
        };

        match result {
            // Not a match, keep looking.
            Ok(false) => continue,
            // Found match!
            Ok(true) => return,
            // Matched, but value is not equal.
            Err(err) => panic!("metric {name:?} found but value mismatch:\n  {err}"),
        }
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

    panic!("expected metric {name:?} with specified attributes not found");
}

/// Asserts that a metric with the given attributes exists in the context.
///
/// Optionally, provide a value that will be asserted too.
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
/// // We don't care about the value, only that it exists.
/// assert_metric!(ctx, "requests");
/// ```
///
/// When asserting against a histogram, specify if you're matching the _count_ of recorded values,
/// or the _sum_ of recorded values:
/// ```
/// use apollo_opentelemetry_test::{TelemetryContext, assert_metric};
/// use opentelemetry::metrics::MeterProvider;
///
/// let ctx = TelemetryContext::new();
///
/// let provider = opentelemetry::global::meter_provider();
/// let meter = provider.meter("test");
/// let histogram = meter.u64_histogram("example").build();
/// histogram.record(1, &[]);
/// histogram.record(2, &[]);
///
/// assert_metric!(ctx, "example", count: 2);
/// assert_metric!(ctx, "example", sum: 3);
/// ```
#[macro_export]
macro_rules! assert_metric {
    // assert_metric!(cx, "example");
    ($ctx:expr, $name:expr) => {{
        $crate::private::assert_metric(&$ctx.metrics(), $name, None, &[]);
    }};
    // assert_metric!(cx, "example", "attr" = "value");
    ($ctx:expr, $name:expr, $($key:literal = $attr_value:expr),+ $(,)?) => {{
        let attrs = $crate::assert_metric!(@attrs $($key = $attr_value),+);
        $crate::private::assert_metric(&$ctx.metrics(), $name, None, attrs);
    }};

    // assert_metric!(cx, "example", 6);
    ($ctx:expr, $name:expr, $value:literal) => {{
        $crate::assert_metric!($ctx, $name, value: $value);
    }};
    // assert_metric!(cx, "example", count: 7);
    ($ctx:expr, $name:expr, $measure_type:ident: $value:literal) => {{
        let expected = $crate::assert_metric!(@metric_value $measure_type: $value);
        $crate::private::assert_metric(&$ctx.metrics(), $name, Some(expected), &[]);
    }};
    // assert_metric!(cx, "example", 6, "attr" = "value");
    ($ctx:expr, $name:expr, $value:literal, $($key:literal = $attr_value:expr),+ $(,)?) => {{
        $crate::assert_metric!($ctx, $name, value: $value, $($key = $attr_value),+);
    }};
    // assert_metric!(cx, "example", sum: 7, "attr" = "value");
    ($ctx:expr, $name:expr, $measure_type:ident: $value:literal, $($key:literal = $attr_value:expr),+ $(,)?) => {{
        let attrs = $crate::assert_metric!(@attrs $($key = $attr_value),+);
        let expected = $crate::assert_metric!(@metric_value $measure_type: $value);
        $crate::private::assert_metric(&$ctx.metrics(), $name, Some(expected), attrs);
    }};

    // Build an expected attributes matcher
    (@attrs $($key:literal = $attr_value:expr),+) => {{
        use $crate::private::{ExpectedAttr, AttributeMatcher};
        &[$(ExpectedAttr { key: $key, value: &$attr_value as &dyn AttributeMatcher }),+]
    }};

    // Build an expected metric value matcher
    (@metric_value value: $value:literal) => {
        $crate::private::MatchMetricValue::Value(&$value as &dyn $crate::private::AttributeMatcher)
    };
    (@metric_value sum: $value:literal) => {
        $crate::private::MatchMetricValue::Sum(&$value as &dyn $crate::private::AttributeMatcher)
    };
    (@metric_value count: $value:literal) => {
        $crate::private::MatchMetricValue::Count(&$value as &dyn $crate::private::AttributeMatcher)
    };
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
