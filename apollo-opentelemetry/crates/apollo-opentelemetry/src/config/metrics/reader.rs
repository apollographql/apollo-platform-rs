//! Metric reader configuration.
//!
//! See the [OpenTelemetry Metrics SDK specification](https://opentelemetry.io/docs/specs/otel/metrics/sdk/)
//! for details on reader behavior and defaults.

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
/// Collects and exports metrics at regular intervals. See the
/// [SDK specification](https://opentelemetry.io/docs/specs/otel/metrics/sdk/#periodic-exporting-metricreader)
/// for details.
#[configuration]
pub(crate) struct PeriodicMetricReaderConfig {
    /// Exporter configuration.
    #[config(required)]
    pub(crate) exporter: MetricExporter,

    /// Interval between exports (in milliseconds).
    ///
    /// Default: 60000ms (1 minute) per [SDK specification](https://opentelemetry.io/docs/specs/otel/metrics/sdk/#periodic-exporting-metricreader).
    #[config(default = 60000)]
    pub(crate) interval: u64,

    /// Export timeout (in milliseconds).
    ///
    /// Default: 30000ms per [SDK specification](https://opentelemetry.io/docs/specs/otel/metrics/sdk/#periodic-exporting-metricreader).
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
/// See the [OpenTelemetry specification](https://opentelemetry.io/docs/specs/otel/configuration/sdk-environment-variables/)
/// for details.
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
