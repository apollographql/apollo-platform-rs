//! Metric view configuration.
//!
//! See the [view specification](https://opentelemetry.io/docs/specs/otel/metrics/sdk/#view)
//! for details.

use apollo_configuration::configuration;
use opentelemetry::Key;
use opentelemetry_sdk::metrics::{Aggregation, Instrument, InstrumentKind, Stream, StreamBuilder};

/// View configuration for customizing metric aggregation.
///
/// See the [view specification](https://opentelemetry.io/docs/specs/otel/metrics/sdk/#view)
/// for details.
#[configuration]
pub(crate) struct ViewConfig {
    /// Selector to match instruments.
    pub(crate) selector: ViewSelectorConfig,

    /// Stream configuration to apply to matched instruments.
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
    pub(crate) aggregation: AggregationConfig,

    /// Maximum number of distinct attribute combinations to track.
    pub(crate) aggregation_cardinality_limit: Option<u32>,

    /// Attribute keys to include or exclude from the stream.
    pub(crate) attribute_keys: AttributeKeysConfig,
}

/// Configuration for filtering attribute keys in a metric stream.
#[configuration]
pub(crate) struct AttributeKeysConfig {
    /// Attribute keys to include. If empty, all attributes are included.
    pub(crate) included: Vec<String>,

    /// Attribute keys to exclude. Applied after `included`.
    pub(crate) excluded: Vec<String>,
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

impl From<InstrumentType> for InstrumentKind {
    fn from(value: InstrumentType) -> Self {
        match value {
            InstrumentType::Counter => InstrumentKind::Counter,
            InstrumentType::UpDownCounter => InstrumentKind::UpDownCounter,
            InstrumentType::Histogram => InstrumentKind::Histogram,
            InstrumentType::Gauge => InstrumentKind::Gauge,
            InstrumentType::ObservableCounter => InstrumentKind::ObservableCounter,
            InstrumentType::ObservableUpDownCounter => InstrumentKind::ObservableUpDownCounter,
            InstrumentType::ObservableGauge => InstrumentKind::ObservableGauge,
        }
    }
}

impl From<&AggregationConfig> for Aggregation {
    fn from(value: &AggregationConfig) -> Self {
        match value {
            AggregationConfig::Default => Aggregation::Default,
            AggregationConfig::Sum => Aggregation::Sum,
            AggregationConfig::LastValue => Aggregation::LastValue,
            AggregationConfig::Drop => Aggregation::Drop,
            AggregationConfig::ExplicitBucketHistogram(config) => {
                Aggregation::ExplicitBucketHistogram {
                    boundaries: config.boundaries.clone(),
                    record_min_max: config.record_min_max,
                }
            }
            AggregationConfig::Base2ExponentialBucketHistogram(config) => {
                Aggregation::Base2ExponentialHistogram {
                    max_size: config.max_size,
                    max_scale: config.max_scale.clamp(i8::MIN as i32, i8::MAX as i32) as i8,
                    record_min_max: config.record_min_max,
                }
            }
        }
    }
}

impl ViewSelectorConfig {
    /// Returns true if this selector matches the given instrument.
    pub(crate) fn matches(&self, instrument: &Instrument) -> bool {
        if let Some(ref name_pattern) = self.instrument_name
            && !matches_wildcard(name_pattern, instrument.name())
        {
            return false;
        }

        if let Some(instrument_type) = self.instrument_type
            && InstrumentKind::from(instrument_type) != instrument.kind()
        {
            return false;
        }

        if let Some(ref unit) = self.unit
            && instrument.unit() != unit.as_str()
        {
            return false;
        }

        if let Some(ref meter_name) = self.meter_name
            && instrument.scope().name() != meter_name
        {
            return false;
        }

        if let Some(ref meter_version) = self.meter_version
            && instrument.scope().version() != Some(meter_version.as_str())
        {
            return false;
        }

        if let Some(ref meter_schema_url) = self.meter_schema_url
            && instrument.scope().schema_url() != Some(meter_schema_url.as_str())
        {
            return false;
        }

        true
    }
}

/// Simple wildcard matching supporting `*` as a glob pattern.
fn matches_wildcard(pattern: &str, value: &str) -> bool {
    if pattern == "*" {
        return true;
    }

    if !pattern.contains('*') {
        return pattern == value;
    }

    // Handle prefix wildcard (e.g., "*.bar")
    if let Some(suffix) = pattern.strip_prefix('*')
        && !suffix.contains('*')
    {
        return value.ends_with(suffix);
    }

    // Handle suffix wildcard (e.g., "foo.*")
    if let Some(prefix) = pattern.strip_suffix('*')
        && !prefix.contains('*')
    {
        return value.starts_with(prefix);
    }

    // Handle both prefix and suffix wildcards (e.g., "*foo*")
    if pattern.starts_with('*') && pattern.ends_with('*') {
        let middle = &pattern[1..pattern.len() - 1];
        if !middle.contains('*') {
            return value.contains(middle);
        }
    }

    // For more complex patterns, fall back to a simple split-based approach
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.is_empty() {
        return true;
    }

    let mut remaining = value;

    // First part must be a prefix (unless pattern starts with *)
    if !pattern.starts_with('*') {
        let first = parts[0];
        if !remaining.starts_with(first) {
            return false;
        }
        remaining = &remaining[first.len()..];
    }

    // Middle parts must appear in order
    for part in parts
        .iter()
        .skip(if pattern.starts_with('*') { 0 } else { 1 })
    {
        if part.is_empty() {
            continue;
        }
        if let Some(pos) = remaining.find(part) {
            remaining = &remaining[pos + part.len()..];
        } else {
            return false;
        }
    }

    // Last part must be a suffix (unless pattern ends with *)
    if !pattern.ends_with('*') && !parts.is_empty() {
        let last = parts[parts.len() - 1];
        if !last.is_empty() && !remaining.is_empty() {
            return false;
        }
    }

    true
}

impl ViewStreamConfig {
    /// Converts this stream configuration to an SDK Stream.
    pub(crate) fn to_stream(&self) -> Stream {
        let mut builder = StreamBuilder::default();

        if let Some(ref name) = self.name {
            builder = builder.with_name(name.clone());
        }

        if let Some(ref description) = self.description {
            builder = builder.with_description(description.clone());
        }

        if !matches!(self.aggregation, AggregationConfig::Default) {
            builder = builder.with_aggregation(Aggregation::from(&self.aggregation));
        }

        if let Some(limit) = self.aggregation_cardinality_limit {
            builder = builder.with_cardinality_limit(limit as usize);
        }

        // Compute effective allowed keys: included - excluded.
        // Note: The Rust SDK only supports an allow-list. If only `excluded` is set
        // without `included`, the exclusions cannot be applied (all attributes are kept).
        if !self.attribute_keys.included.is_empty() {
            let excluded_set: std::collections::HashSet<&str> = self
                .attribute_keys
                .excluded
                .iter()
                .map(|s| s.as_str())
                .collect();
            let keys: Vec<Key> = self
                .attribute_keys
                .included
                .iter()
                .filter(|k| !excluded_set.contains(k.as_str()))
                .map(|k| Key::new(k.clone()))
                .collect();
            builder = builder.with_allowed_attribute_keys(keys);
        }

        // StreamBuilder::build() only fails for invalid cardinality limits (< 1).
        // We use Option<u32> so None means default, and Some(0) would be invalid,
        // but the SDK handles this gracefully.
        builder.build().expect("valid stream configuration")
    }
}

impl ViewConfig {
    /// Creates a view function that can be passed to `MeterProviderBuilder::with_view`.
    pub(crate) fn to_view(&self) -> impl Fn(&Instrument) -> Option<Stream> + Send + Sync + 'static {
        let selector = self.selector.clone();
        let stream_config = self.stream.clone();

        move |instrument: &Instrument| {
            if selector.matches(instrument) {
                Some(stream_config.to_stream())
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_match_star_matches_anything() {
        assert!(matches_wildcard("*", "anything"));
        assert!(matches_wildcard("*", ""));
        assert!(matches_wildcard("*", "foo.bar.baz"));
    }

    #[test]
    fn wildcard_match_exact() {
        assert!(matches_wildcard("foo", "foo"));
        assert!(!matches_wildcard("foo", "bar"));
        assert!(!matches_wildcard("foo", "foobar"));
    }

    #[test]
    fn wildcard_match_prefix() {
        assert!(matches_wildcard("foo.*", "foo.bar"));
        assert!(matches_wildcard("foo.*", "foo."));
        assert!(matches_wildcard("http.*", "http.request.duration"));
        assert!(!matches_wildcard("foo.*", "bar.baz"));
        assert!(!matches_wildcard("foo.*", "foo"));
    }

    #[test]
    fn wildcard_match_suffix() {
        assert!(matches_wildcard("*.bar", "foo.bar"));
        assert!(matches_wildcard("*.bar", ".bar"));
        assert!(matches_wildcard("*.duration", "http.request.duration"));
        assert!(!matches_wildcard("*.bar", "bar.baz"));
    }

    #[test]
    fn wildcard_match_contains() {
        assert!(matches_wildcard("*request*", "http.request.duration"));
        assert!(matches_wildcard("*foo*", "foo"));
        assert!(matches_wildcard("*foo*", "xfoobar"));
        assert!(!matches_wildcard("*foo*", "bar"));
    }

    #[test]
    fn instrument_kind_conversion() {
        assert_eq!(
            InstrumentKind::from(InstrumentType::Counter),
            InstrumentKind::Counter
        );
        assert_eq!(
            InstrumentKind::from(InstrumentType::Histogram),
            InstrumentKind::Histogram
        );
        assert_eq!(
            InstrumentKind::from(InstrumentType::Gauge),
            InstrumentKind::Gauge
        );
        assert_eq!(
            InstrumentKind::from(InstrumentType::ObservableCounter),
            InstrumentKind::ObservableCounter
        );
    }

    #[test]
    fn aggregation_conversion_simple_variants() {
        assert!(matches!(
            Aggregation::from(&AggregationConfig::Default),
            Aggregation::Default
        ));
        assert!(matches!(
            Aggregation::from(&AggregationConfig::Sum),
            Aggregation::Sum
        ));
        assert!(matches!(
            Aggregation::from(&AggregationConfig::LastValue),
            Aggregation::LastValue
        ));
        assert!(matches!(
            Aggregation::from(&AggregationConfig::Drop),
            Aggregation::Drop
        ));
    }

    #[test]
    fn aggregation_conversion_explicit_histogram() {
        let config = AggregationConfig::ExplicitBucketHistogram(ExplicitBucketHistogramConfig {
            boundaries: vec![0.1, 0.5, 1.0, 5.0],
            record_min_max: false,
        });

        match Aggregation::from(&config) {
            Aggregation::ExplicitBucketHistogram {
                boundaries,
                record_min_max,
            } => {
                assert_eq!(boundaries, vec![0.1, 0.5, 1.0, 5.0]);
                assert!(!record_min_max);
            }
            _ => panic!("expected ExplicitBucketHistogram"),
        }
    }

    #[test]
    fn aggregation_conversion_exponential_histogram() {
        let config = AggregationConfig::Base2ExponentialBucketHistogram(
            Base2ExponentialBucketHistogramConfig {
                max_size: 200,
                max_scale: 10,
                record_min_max: true,
            },
        );

        match Aggregation::from(&config) {
            Aggregation::Base2ExponentialHistogram {
                max_size,
                max_scale,
                record_min_max,
            } => {
                assert_eq!(max_size, 200);
                assert_eq!(max_scale, 10);
                assert!(record_min_max);
            }
            _ => panic!("expected Base2ExponentialHistogram"),
        }
    }

    #[test]
    fn aggregation_conversion_exponential_histogram_clamps_scale() {
        let config = AggregationConfig::Base2ExponentialBucketHistogram(
            Base2ExponentialBucketHistogramConfig {
                max_size: 160,
                max_scale: 1000, // exceeds i8::MAX
                record_min_max: true,
            },
        );

        match Aggregation::from(&config) {
            Aggregation::Base2ExponentialHistogram { max_scale, .. } => {
                assert_eq!(max_scale, i8::MAX);
            }
            _ => panic!("expected Base2ExponentialHistogram"),
        }
    }
}
