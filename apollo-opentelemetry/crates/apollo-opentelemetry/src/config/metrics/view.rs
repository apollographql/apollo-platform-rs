//! Metric view configuration.
//!
//! See the [view specification](https://opentelemetry.io/docs/specs/otel/metrics/sdk/#view)
//! for details.

use apollo_configuration::configuration;

/// View configuration for customizing metric aggregation.
///
/// See the [view specification](https://opentelemetry.io/docs/specs/otel/metrics/sdk/#view)
/// for details.
#[configuration]
pub(crate) struct ViewConfig {
    /// Selector to match instruments.
    #[config(default)]
    pub(crate) selector: ViewSelectorConfig,

    /// Stream configuration to apply to matched instruments.
    #[config(default)]
    pub(crate) stream: ViewStreamConfig,
}

/// Selector for matching instruments in a view.
#[configuration]
pub(crate) struct ViewSelectorConfig {
    /// Match instruments by name (supports wildcards).
    pub(crate) instrument_name: Option<String>,

    /// Match instruments by type.
    pub(crate) instrument_type: Option<InstrumentType>,

    /// Match instruments by unit.
    pub(crate) unit: Option<String>,

    /// Match instruments by meter name.
    pub(crate) meter_name: Option<String>,

    /// Match instruments by meter version.
    pub(crate) meter_version: Option<String>,

    /// Match instruments by meter schema URL.
    pub(crate) meter_schema_url: Option<String>,
}

/// Instrument types for view selection.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub(crate) enum InstrumentType {
    Counter,
    UpDownCounter,
    Histogram,
    Gauge,
    ObservableCounter,
    ObservableUpDownCounter,
    ObservableGauge,
}

/// Stream configuration for a view.
#[configuration]
pub(crate) struct ViewStreamConfig {
    /// Override the instrument name.
    pub(crate) name: Option<String>,

    /// Override the instrument description.
    pub(crate) description: Option<String>,

    /// Aggregation configuration.
    #[config(default)]
    pub(crate) aggregation: AggregationConfig,

    /// Attribute keys to include (drop all others). Empty means include all.
    pub(crate) attribute_keys: Vec<String>,
}

/// Aggregation configuration.
#[configuration]
pub(crate) enum AggregationConfig {
    /// Default aggregation based on instrument type.
    #[config(default)]
    Default,
    /// Sum aggregation.
    Sum,
    /// Last value aggregation.
    LastValue,
    /// Drop all measurements.
    Drop,
    /// Explicit bucket histogram.
    ExplicitBucketHistogram(ExplicitBucketHistogramConfig),
    /// Base2 exponential bucket histogram.
    Base2ExponentialBucketHistogram(Base2ExponentialBucketHistogramConfig),
}

/// Explicit bucket histogram configuration.
#[configuration]
pub(crate) struct ExplicitBucketHistogramConfig {
    /// Bucket boundaries.
    #[config(skip_validate)]
    pub(crate) boundaries: Vec<f64>,

    /// Whether to record min and max values.
    #[config(default = true)]
    pub(crate) record_min_max: bool,
}

/// Base2 exponential bucket histogram configuration.
#[configuration]
pub(crate) struct Base2ExponentialBucketHistogramConfig {
    /// Maximum number of buckets.
    #[config(default = 160)]
    pub(crate) max_size: u32,

    /// Maximum scale.
    #[config(default = 20)]
    pub(crate) max_scale: i32,

    /// Whether to record min and max values.
    #[config(default = true)]
    pub(crate) record_min_max: bool,
}
