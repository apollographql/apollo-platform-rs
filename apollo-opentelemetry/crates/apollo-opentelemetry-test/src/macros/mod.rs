//! Assertion and snapshot macros for telemetry testing.

mod logs;
mod metrics;
mod traces;
mod value_match;

use std::fmt::Debug;

use opentelemetry::Value;
use opentelemetry::logs::AnyValue;

// Re-export assertion functions
pub use logs::{MessageMatch, assert_log_with_attrs, level_to_severity};
pub use metrics::assert_metric;
pub use traces::assert_span_with_attrs;

// Re-export types for macros
pub use value_match::{AttributeMatcher, MatchMetricValue};
use value_match::{describe_any_value, describe_value};

/// An expected attribute for assertions.
///
/// `value` is `Some(matcher)` to require the attribute be present and match, or
/// `None` to require it be absent.
pub struct ExpectedAttr<'a> {
    pub key: &'a str,
    pub value: Option<&'a dyn AttributeMatcher>,
}

impl ExpectedAttr<'_> {
    /// Checks this expectation against the span/metric `Value` found for its key,
    /// or `None` when the key is absent from the data point.
    ///
    /// Returns `Err(message)` describing the mismatch, ready to surface in an
    /// assertion failure.
    pub(crate) fn check_value(&self, actual: Option<&Value>) -> Result<(), String> {
        match (self.value, actual) {
            (None, None) => Ok(()),
            (None, Some(found)) => Err(format!(
                "  {}: expected absent, got {}",
                self.key,
                describe_value(found),
            )),
            (Some(matcher), Some(found)) if matcher.matches_value(found) => Ok(()),
            (Some(matcher), Some(found)) => Err(format_type_mismatch(
                self.key,
                matcher.expected_type(),
                &matcher,
                &describe_value(found),
            )),
            (Some(_), None) => Err(format_attr_not_found(self.key)),
        }
    }

    /// Checks this expectation against the log `AnyValue` found for its key, or
    /// `None` when the key is absent from the record.
    ///
    /// Returns `Err(message)` describing the mismatch, ready to surface in an
    /// assertion failure.
    pub(crate) fn check_any_value(&self, actual: Option<&AnyValue>) -> Result<(), String> {
        match (self.value, actual) {
            (None, None) => Ok(()),
            (None, Some(found)) => Err(format!(
                "  {}: expected absent, got {}",
                self.key,
                describe_any_value(found),
            )),
            (Some(matcher), Some(found)) if matcher.matches_any_value(found) => Ok(()),
            (Some(matcher), Some(found)) => Err(format_type_mismatch(
                self.key,
                matcher.expected_type(),
                &matcher,
                &describe_any_value(found),
            )),
            (Some(_), None) => Err(format_attr_not_found(self.key)),
        }
    }
}

/// Builds an `[ExpectedAttr; N]` array from a mixed sequence of `"key" = value`
/// presence matchers and `!"key"` absence matchers. Shared by every assertion
/// macro so the two spellings parse identically everywhere.
#[doc(hidden)]
#[macro_export]
macro_rules! __build_attrs {
    // Terminal: emit the accumulated array literal, absorbing trailing commas
    // (the span muncher can leave a dangling one).
    (@acc [$($acc:tt)*] $(,)*) => { [$($acc)*] };

    // Absence: `!"key"`
    (@acc [$($acc:tt)*] !$key:literal $(, $($rest:tt)*)?) => {
        $crate::__build_attrs!(@acc [
            $($acc)*
            $crate::private::ExpectedAttr {
                key: $key,
                value: None,
            },
        ] $($($rest)*)?)
    };

    // Presence: `"key" = value`
    (@acc [$($acc:tt)*] $key:literal = $value:expr $(, $($rest:tt)*)?) => {
        $crate::__build_attrs!(@acc [
            $($acc)*
            $crate::private::ExpectedAttr {
                key: $key,
                value: Some(&$value as &dyn $crate::private::AttributeMatcher),
            },
        ] $($($rest)*)?)
    };

    // Entry point.
    ($($attrs:tt)+) => {
        $crate::__build_attrs!(@acc [] $($attrs)+)
    };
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
