//! Assertion and snapshot macros for telemetry testing.

mod logs;
mod metrics;
mod traces;

use std::fmt::Debug;

use opentelemetry::Value;

use crate::ser::AttributeMatcher;

// Re-export assertion functions
pub use logs::{assert_log_with_attrs, find_log, level_to_severity, log_attrs_match};
pub use metrics::assert_metric_with_attrs;
pub use traces::assert_span_with_attrs;

// Re-export types for macros
pub use logs::{DynAttributeMatcher, ExpectedAttr};
pub use metrics::{DynMetricAttributeMatcher, ExpectedMetricAttr};
pub use traces::{DynSpanAttributeMatcher, ExpectedSpanAttr};

/// Object-safe matcher for span/metric attributes (uses Value).
pub trait DynValueMatcher: Debug {
    fn matches(&self, actual: &Value) -> bool;
    fn expected_type(&self) -> &'static str;
}

impl<T: AttributeMatcher + Debug> DynValueMatcher for T {
    fn matches(&self, actual: &Value) -> bool {
        self.matches_value(actual)
    }
    fn expected_type(&self) -> &'static str {
        AttributeMatcher::expected_type(self)
    }
}

/// Extracts the test function name from a type name string.
///
/// Used in snapshot macros with the `fn f() {}` pattern to derive snapshot names.
pub fn extract_test_name(full_type_name: &str) -> &str {
    let name = &full_type_name[..full_type_name.len() - 3];
    name.rsplit("::").next().unwrap_or(name)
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
