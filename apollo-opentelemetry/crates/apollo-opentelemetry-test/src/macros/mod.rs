//! Assertion and snapshot macros for telemetry testing.

mod logs;
mod metrics;
mod traces;
mod value_match;

use std::fmt::Debug;

// Re-export assertion functions
pub use logs::{assert_log_with_attrs, level_to_severity};
pub use metrics::assert_metric_with_attrs;
pub use traces::assert_span_with_attrs;

// Re-export types for macros
pub use value_match::AttributeMatcher;

/// An expected attribute key-value pair for assertions.
pub struct ExpectedAttr<'a> {
    pub key: &'a str,
    pub value: &'a dyn AttributeMatcher,
}

/// Extracts the test function name from a type name string.
///
/// Used in snapshot macros with the `fn f() {}` pattern to derive snapshot names.
/// Given a type name like `"my_crate::tests::test_foo::f"`, this removes the
/// `::f` suffix (3 chars) and extracts the final segment to get `"test_foo"`.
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
