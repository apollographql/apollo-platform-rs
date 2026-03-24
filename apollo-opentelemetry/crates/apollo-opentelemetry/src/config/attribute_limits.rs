//! Global attribute limits configuration.
//!
//! See [`AttributeLimits`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#attributelimits)
//! in the declarative configuration schema.

use apollo_configuration::configuration;

/// Global limits for attributes across all signals.
///
/// These limits apply to spans, log records, and other telemetry data.
/// See [`AttributeLimits`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#attributelimits)
/// in the declarative configuration schema.
#[configuration]
pub(crate) struct AttributeLimitsConfig {
    /// Maximum number of attributes per span, event, or link.
    ///
    /// Default: 128.
    #[config(default = 128)]
    pub(crate) attribute_count_limit: u32,

    /// Maximum length of string attribute values. Longer values will be truncated.
    ///
    /// No default limit.
    pub(crate) attribute_value_length_limit: Option<u32>,
}
