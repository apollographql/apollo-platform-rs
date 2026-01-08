//! Serializable metric types for snapshot testing.

use std::collections::BTreeMap;

use opentelemetry_sdk::metrics::data::{
    AggregatedMetrics, Gauge, GaugeDataPoint, Histogram, HistogramDataPoint, MetricData, Sum,
    SumDataPoint,
};
use serde::Serialize;

/// Collects metrics from a ResourceMetrics into serializable form.
pub fn collect_metrics_from_resource(
    resource_metrics: &opentelemetry_sdk::metrics::data::ResourceMetrics,
    result: &mut Vec<SerializableMetric>,
) {
    for scope_metrics in resource_metrics.scope_metrics() {
        for metric in scope_metrics.metrics() {
            let data = match metric.data() {
                AggregatedMetrics::F64(data) => SerializableMetricData::from(data),
                AggregatedMetrics::U64(data) => SerializableMetricData::from(data),
                AggregatedMetrics::I64(data) => SerializableMetricData::from(data),
            };

            result.push(SerializableMetric {
                name: metric.name().to_string(),
                description: metric.description().to_string(),
                unit: metric.unit().to_string(),
                data,
            });
        }
    }
}

impl<T: Into<SerializableValue> + Copy> From<&MetricData<T>> for SerializableMetricData {
    fn from(data: &MetricData<T>) -> Self {
        match data {
            MetricData::Gauge(gauge) => Self::from(gauge),
            MetricData::Sum(sum) => Self::from(sum),
            MetricData::Histogram(histogram) => Self::from(histogram),
            MetricData::ExponentialHistogram(_) => Self::Unknown,
        }
    }
}

impl<T: Into<SerializableValue> + Copy> From<&Gauge<T>> for SerializableMetricData {
    fn from(gauge: &Gauge<T>) -> Self {
        Self::Gauge {
            data_points: gauge
                .data_points()
                .map(SerializableDataPoint::from)
                .collect(),
        }
    }
}

impl<T: Into<SerializableValue> + Copy> From<&Sum<T>> for SerializableMetricData {
    fn from(sum: &Sum<T>) -> Self {
        Self::Sum {
            data_points: sum.data_points().map(SerializableDataPoint::from).collect(),
            is_monotonic: sum.is_monotonic(),
            temporality: format!("{:?}", sum.temporality()),
        }
    }
}

impl<T: Into<SerializableValue> + Copy> From<&Histogram<T>> for SerializableMetricData {
    fn from(histogram: &Histogram<T>) -> Self {
        Self::Histogram {
            data_points: histogram
                .data_points()
                .map(SerializableHistogramPoint::from)
                .collect(),
            temporality: format!("{:?}", histogram.temporality()),
        }
    }
}

impl<T: Into<SerializableValue> + Copy> From<&GaugeDataPoint<T>> for SerializableDataPoint {
    fn from(dp: &GaugeDataPoint<T>) -> Self {
        Self {
            attributes: dp
                .attributes()
                .map(|kv| (kv.key.to_string(), format!("{}", kv.value)))
                .collect(),
            value: dp.value().into(),
        }
    }
}

impl<T: Into<SerializableValue> + Copy> From<&SumDataPoint<T>> for SerializableDataPoint {
    fn from(dp: &SumDataPoint<T>) -> Self {
        Self {
            attributes: dp
                .attributes()
                .map(|kv| (kv.key.to_string(), format!("{}", kv.value)))
                .collect(),
            value: dp.value().into(),
        }
    }
}

impl<T: Into<SerializableValue> + Copy> From<&HistogramDataPoint<T>>
    for SerializableHistogramPoint
{
    fn from(dp: &HistogramDataPoint<T>) -> Self {
        Self {
            attributes: dp
                .attributes()
                .map(|kv| (kv.key.to_string(), format!("{}", kv.value)))
                .collect(),
            count: dp.count(),
            sum: Some(dp.sum().into()),
            min: dp.min().map(Into::into),
            max: dp.max().map(Into::into),
            bounds: dp.bounds().collect(),
            bucket_counts: dp.bucket_counts().collect(),
        }
    }
}

/// A serializable representation of a metric for snapshot testing.
#[derive(Debug, Clone, Serialize)]
pub struct SerializableMetric {
    /// The metric name.
    pub name: String,
    /// The metric description.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The metric unit.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unit: String,
    /// The metric data.
    pub data: SerializableMetricData,
}

/// The data type for a metric.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type")]
pub enum SerializableMetricData {
    /// A gauge metric (instantaneous value).
    Gauge {
        data_points: Vec<SerializableDataPoint>,
    },
    /// A sum metric (counter or up-down counter).
    Sum {
        data_points: Vec<SerializableDataPoint>,
        is_monotonic: bool,
        temporality: String,
    },
    /// A histogram metric.
    Histogram {
        data_points: Vec<SerializableHistogramPoint>,
        temporality: String,
    },
    /// Unknown metric type.
    Unknown,
}

/// A serializable data point for gauge and sum metrics.
#[derive(Debug, Clone, Serialize)]
pub struct SerializableDataPoint {
    /// Data point attributes.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, String>,
    /// The metric value.
    pub value: SerializableValue,
}

/// A serializable histogram data point.
#[derive(Debug, Clone, Serialize)]
pub struct SerializableHistogramPoint {
    /// Data point attributes.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, String>,
    /// The count of values in this histogram.
    pub count: u64,
    /// The sum of all values.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sum: Option<SerializableValue>,
    /// The minimum value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<SerializableValue>,
    /// The maximum value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<SerializableValue>,
    /// Bucket boundaries.
    pub bounds: Vec<f64>,
    /// Bucket counts.
    pub bucket_counts: Vec<u64>,
}

/// A serializable metric value.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum SerializableValue {
    /// An unsigned 64-bit integer.
    UInt(u64),
    /// A signed 64-bit integer.
    Int(i64),
    /// A 64-bit floating point number.
    Float(f64),
}

impl From<f64> for SerializableValue {
    fn from(v: f64) -> Self {
        Self::Float(v)
    }
}

impl From<u64> for SerializableValue {
    fn from(v: u64) -> Self {
        Self::UInt(v)
    }
}

impl From<i64> for SerializableValue {
    fn from(v: i64) -> Self {
        Self::Int(v)
    }
}
