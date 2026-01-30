//! Metric types for snapshot testing.

use std::collections::BTreeMap;

use opentelemetry_sdk::metrics::data::{
    AggregatedMetrics, Gauge, GaugeDataPoint, Histogram, HistogramDataPoint,
    MetricData as SdkMetricData, Sum, SumDataPoint,
};
use serde::Serialize;

/// Serializable resource metrics containing all metrics from a resource.
#[derive(Debug, Clone, Serialize)]
pub struct ResourceMetrics {
    /// The metrics in this resource.
    pub metrics: Vec<Metric>,
}

impl From<&opentelemetry_sdk::metrics::data::ResourceMetrics> for ResourceMetrics {
    fn from(resource_metrics: &opentelemetry_sdk::metrics::data::ResourceMetrics) -> Self {
        Self {
            metrics: resource_metrics
                .scope_metrics()
                .flat_map(|sm| {
                    sm.metrics().map(|metric| {
                        let data = match metric.data() {
                            AggregatedMetrics::F64(data) => MetricData::from(data),
                            AggregatedMetrics::U64(data) => MetricData::from(data),
                            AggregatedMetrics::I64(data) => MetricData::from(data),
                        };
                        Metric {
                            name: metric.name().to_string(),
                            description: metric.description().to_string(),
                            unit: metric.unit().to_string(),
                            data,
                        }
                    })
                })
                .collect(),
        }
    }
}

impl<T: Into<Value> + Copy> From<&SdkMetricData<T>> for MetricData {
    fn from(data: &SdkMetricData<T>) -> Self {
        match data {
            SdkMetricData::Gauge(gauge) => Self::from(gauge),
            SdkMetricData::Sum(sum) => Self::from(sum),
            SdkMetricData::Histogram(histogram) => Self::from(histogram),
            SdkMetricData::ExponentialHistogram(_) => Self::Unknown,
        }
    }
}

impl<T: Into<Value> + Copy> From<&Gauge<T>> for MetricData {
    fn from(gauge: &Gauge<T>) -> Self {
        Self::Gauge {
            data_points: gauge.data_points().map(DataPoint::from).collect(),
        }
    }
}

impl<T: Into<Value> + Copy> From<&Sum<T>> for MetricData {
    fn from(sum: &Sum<T>) -> Self {
        Self::Sum {
            data_points: sum.data_points().map(DataPoint::from).collect(),
            is_monotonic: sum.is_monotonic(),
            temporality: format!("{:?}", sum.temporality()),
        }
    }
}

impl<T: Into<Value> + Copy> From<&Histogram<T>> for MetricData {
    fn from(histogram: &Histogram<T>) -> Self {
        Self::Histogram {
            data_points: histogram.data_points().map(HistogramPoint::from).collect(),
            temporality: format!("{:?}", histogram.temporality()),
        }
    }
}

impl<T: Into<Value> + Copy> From<&GaugeDataPoint<T>> for DataPoint {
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

impl<T: Into<Value> + Copy> From<&SumDataPoint<T>> for DataPoint {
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

impl<T: Into<Value> + Copy> From<&HistogramDataPoint<T>> for HistogramPoint {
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

/// A metric captured during a test, used in snapshots and assertions.
#[derive(Debug, Clone, Serialize)]
pub struct Metric {
    /// The metric name.
    pub name: String,
    /// The metric description.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The metric unit.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unit: String,
    /// The metric data.
    pub data: MetricData,
}

/// The data type for a metric.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type")]
pub enum MetricData {
    /// A gauge metric (instantaneous value).
    Gauge { data_points: Vec<DataPoint> },
    /// A sum metric (counter or up-down counter).
    Sum {
        data_points: Vec<DataPoint>,
        is_monotonic: bool,
        temporality: String,
    },
    /// A histogram metric.
    Histogram {
        data_points: Vec<HistogramPoint>,
        temporality: String,
    },
    /// Unknown metric type.
    Unknown,
}

/// A data point for gauge and sum metrics.
#[derive(Debug, Clone, Serialize)]
pub struct DataPoint {
    /// Data point attributes.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, String>,
    /// The metric value.
    pub value: Value,
}

/// A histogram data point.
#[derive(Debug, Clone, Serialize)]
pub struct HistogramPoint {
    /// Data point attributes.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, String>,
    /// The count of values in this histogram.
    pub count: u64,
    /// The sum of all values.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sum: Option<Value>,
    /// The minimum value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<Value>,
    /// The maximum value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<Value>,
    /// Bucket boundaries.
    pub bounds: Vec<f64>,
    /// Bucket counts.
    pub bucket_counts: Vec<u64>,
}

/// A metric value.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum Value {
    /// An unsigned 64-bit integer.
    UInt(u64),
    /// A signed 64-bit integer.
    Int(i64),
    /// A 64-bit floating point number.
    Float(f64),
}

impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Self::Float(v)
    }
}

impl From<u64> for Value {
    fn from(v: u64) -> Self {
        Self::UInt(v)
    }
}

impl From<i64> for Value {
    fn from(v: i64) -> Self {
        Self::Int(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use insta::assert_yaml_snapshot;

    #[test]
    fn test_value_conversions() {
        assert!(matches!(Value::from(2.5f64), Value::Float(_)));
        assert!(matches!(Value::from(42u64), Value::UInt(42)));
        assert!(matches!(Value::from(-100i64), Value::Int(-100)));
    }

    #[test]
    fn test_metric_serialization() {
        let mut attrs = BTreeMap::new();
        attrs.insert("service".to_string(), "test".to_string());

        let metric = Metric {
            name: "http.requests".to_string(),
            description: "Number of HTTP requests".to_string(),
            unit: "1".to_string(),
            data: MetricData::Histogram {
                data_points: vec![HistogramPoint {
                    attributes: attrs,
                    count: 10,
                    sum: Some(Value::Float(150.5)),
                    min: Some(Value::Float(5.0)),
                    max: Some(Value::Float(25.0)),
                    bounds: vec![10.0, 20.0],
                    bucket_counts: vec![3, 5, 2],
                }],
                temporality: "Cumulative".to_string(),
            },
        };
        assert_yaml_snapshot!(metric, @r#"
        name: http.requests
        description: Number of HTTP requests
        unit: "1"
        data:
          type: Histogram
          data_points:
            - attributes:
                service: test
              count: 10
              sum: 150.5
              min: 5
              max: 25
              bounds:
                - 10
                - 20
              bucket_counts:
                - 3
                - 5
                - 2
          temporality: Cumulative
        "#);
    }

    #[test]
    fn test_metric_serialization_minimal() {
        // Verifies skip_serializing_if behavior for empty/None fields
        let metric = Metric {
            name: "simple".to_string(),
            description: String::new(),
            unit: String::new(),
            data: MetricData::Gauge {
                data_points: vec![DataPoint {
                    attributes: BTreeMap::new(),
                    value: Value::Int(42),
                }],
            },
        };
        assert_yaml_snapshot!(metric, @r#"
        name: simple
        data:
          type: Gauge
          data_points:
            - value: 42
        "#);
    }
}
