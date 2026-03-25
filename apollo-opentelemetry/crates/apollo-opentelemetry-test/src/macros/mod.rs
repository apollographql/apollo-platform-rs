//! Assertion and snapshot macros for telemetry testing.

mod logs;
mod metrics;
mod traces;
mod value_match;

use std::fmt::Debug;

// Re-export assertion functions
pub use logs::{MessageMatch, assert_log_with_attrs, level_to_severity};
pub use metrics::assert_metric;
pub use traces::assert_span_with_attrs;

// Re-export types for macros
pub use metrics::MatchMetricValue;
pub use value_match::AttributeMatcher;

/// An expected attribute key-value pair for assertions.
pub struct ExpectedAttr<'a> {
    pub key: &'a str,
    pub value: &'a dyn AttributeMatcher,
}

/// Formats an attribute type mismatch error message.
pub fn format_type_mismatch(
    key: &str,
    expected_type: &str,
    expected_value: &dyn Debug,
    actual_description: &str,
) -> String {
    format!(
        "  {}: expected {} with value {:?}, got {}",
        key, expected_type, expected_value, actual_description
    )
}

/// Formats an attribute not found error message.
pub fn format_attr_not_found(key: &str) -> String {
    format!("  {}: attribute not found", key)
}
