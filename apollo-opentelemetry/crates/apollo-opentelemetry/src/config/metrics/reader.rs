//! Metric reader configuration.
//!
//! See [`PeriodicMetricReader`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#periodicmetricreader)
//! in the declarative configuration schema.

use apollo_configuration::configuration;

use crate::config::MetricExporter;

/// Metric reader configuration.
#[configuration]
pub(crate) enum MetricReader {
    /// Periodic reader that exports metrics at regular intervals.
    Periodic(PeriodicMetricReaderConfig),
    /// Pull-based reader for scrape endpoints (e.g., Prometheus).
    Pull(PullMetricReaderConfig),
}

/// Periodic metric reader configuration.
///
/// Collects and exports metrics at regular intervals. See
/// [`PeriodicMetricReader`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#periodicmetricreader)
/// in the declarative configuration schema.
#[configuration]
pub(crate) struct PeriodicMetricReaderConfig {
    /// Exporter configuration.
    #[config(required)]
    pub(crate) exporter: MetricExporter,

    /// Interval between exports (in milliseconds).
    ///
    /// Default: 60000ms (1 minute).
    #[config(default = 60000)]
    pub(crate) interval: u64,

    /// Export timeout (in milliseconds).
    ///
    /// Default: 30000ms.
    #[config(default = 30000)]
    pub(crate) timeout: u64,

    /// Cardinality limits for each instrument type.
    ///
    /// Controls the maximum number of distinct attribute combinations tracked per instrument.
    /// Default: 2000 for all instrument types.
    pub(crate) cardinality_limits: Option<CardinalityLimitsConfig>,
}

/// Pull-based metric reader configuration.
///
/// Used for scrape-based collection (e.g., Prometheus).
#[configuration]
pub(crate) struct PullMetricReaderConfig {
    /// Exporter configuration.
    #[config(required)]
    pub(crate) exporter: MetricExporter,

    /// Cardinality limits for each instrument type.
    ///
    /// Controls the maximum number of distinct attribute combinations tracked per instrument.
    /// Default: 2000 for all instrument types.
    pub(crate) cardinality_limits: Option<CardinalityLimitsConfig>,
}

/// Per-instrument-type cardinality limits for a metric reader.
///
/// Each field limits the number of distinct attribute value combinations tracked for that
/// instrument type. Unset fields fall back to `default`.
///
/// See [`CardinalityLimits`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#cardinalitylimits)
/// in the declarative configuration schema.
#[configuration]
#[derive(Copy)]
pub(crate) struct CardinalityLimitsConfig {
    /// Default limit applied to instrument types that don't have an explicit limit.
    #[config(default = 2000)]
    pub(crate) default: usize,
    /// Limit for `Counter` instruments.
    pub(crate) counter: Option<usize>,
    /// Limit for `Gauge` instruments.
    pub(crate) gauge: Option<usize>,
    /// Limit for `Histogram` instruments.
    pub(crate) histogram: Option<usize>,
    /// Limit for `ObservableCounter` instruments.
    pub(crate) observable_counter: Option<usize>,
    /// Limit for `ObservableGauge` instruments.
    pub(crate) observable_gauge: Option<usize>,
    /// Limit for `ObservableUpDownCounter` instruments.
    pub(crate) observable_up_down_counter: Option<usize>,
    /// Limit for `UpDownCounter` instruments.
    pub(crate) up_down_counter: Option<usize>,
}

impl CardinalityLimitsConfig {
    /// Returns true if all limits are the SDK default (2000), meaning no view is needed.
    pub(crate) fn is_all_default(self) -> bool {
        self.default == 2000
            && self.counter.is_none()
            && self.gauge.is_none()
            && self.histogram.is_none()
            && self.observable_counter.is_none()
            && self.observable_gauge.is_none()
            && self.observable_up_down_counter.is_none()
            && self.up_down_counter.is_none()
    }
}

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;

    use super::*;
    use crate::config::OpenTelemetryConfig;

    fn parse_periodic_reader(yaml: &str) -> PeriodicMetricReaderConfig {
        let config: OpenTelemetryConfig = parse_yaml(
            &format!(
                "meter_provider:\n  readers:\n    - periodic:\n        exporter:\n          console: {{}}\n{yaml}"
            ),
            &Default::default(),
        )
        .unwrap();
        let MetricReader::Periodic(cfg) = &config.meter_provider.readers[0] else {
            panic!("expected Periodic reader");
        };
        cfg.clone()
    }

    #[test]
    fn periodic_reader_defaults() {
        let cfg = parse_periodic_reader("");
        assert_eq!(cfg.interval, 60000);
        assert_eq!(cfg.timeout, 30000);
        assert!(cfg.cardinality_limits.is_none());
    }

    #[test]
    fn cardinality_limits_default_field() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                meter_provider:
                  readers:
                    - periodic:
                        exporter:
                          console: {}
                        cardinality_limits: {}
            "},
            &Default::default(),
        )
        .unwrap();
        let MetricReader::Periodic(cfg) = &config.meter_provider.readers[0] else {
            panic!("expected Periodic reader");
        };
        let limits = cfg.cardinality_limits.unwrap();
        assert_eq!(limits.default, 2000);
        assert!(limits.counter.is_none());
        assert!(limits.histogram.is_none());
        assert!(limits.is_all_default());
    }

    #[test]
    fn cardinality_limits_per_instrument_type() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                meter_provider:
                  readers:
                    - periodic:
                        exporter:
                          console: {}
                        cardinality_limits:
                          default: 500
                          counter: 100
                          gauge: 200
                          histogram: 300
                          observable_counter: 400
                          observable_gauge: 500
                          observable_up_down_counter: 600
                          up_down_counter: 700
            "},
            &Default::default(),
        )
        .unwrap();
        let MetricReader::Periodic(cfg) = &config.meter_provider.readers[0] else {
            panic!("expected Periodic reader");
        };
        let limits = cfg.cardinality_limits.unwrap();
        assert_eq!(limits.default, 500);
        assert_eq!(limits.counter, Some(100));
        assert_eq!(limits.gauge, Some(200));
        assert_eq!(limits.histogram, Some(300));
        assert_eq!(limits.observable_counter, Some(400));
        assert_eq!(limits.observable_gauge, Some(500));
        assert_eq!(limits.observable_up_down_counter, Some(600));
        assert_eq!(limits.up_down_counter, Some(700));
        assert!(!limits.is_all_default());
    }

    #[test]
    fn cardinality_limits_is_all_default_returns_false_for_changed_default() {
        let limits = CardinalityLimitsConfig {
            default: 1000,
            ..Default::default()
        };
        assert!(!limits.is_all_default());
    }

    #[test]
    fn cardinality_limits_is_all_default_returns_false_for_any_instrument_override() {
        for limits in [
            CardinalityLimitsConfig {
                counter: Some(100),
                ..Default::default()
            },
            CardinalityLimitsConfig {
                gauge: Some(100),
                ..Default::default()
            },
            CardinalityLimitsConfig {
                histogram: Some(100),
                ..Default::default()
            },
            CardinalityLimitsConfig {
                observable_counter: Some(100),
                ..Default::default()
            },
            CardinalityLimitsConfig {
                observable_gauge: Some(100),
                ..Default::default()
            },
            CardinalityLimitsConfig {
                observable_up_down_counter: Some(100),
                ..Default::default()
            },
            CardinalityLimitsConfig {
                up_down_counter: Some(100),
                ..Default::default()
            },
        ] {
            assert!(!limits.is_all_default());
        }
    }
}
