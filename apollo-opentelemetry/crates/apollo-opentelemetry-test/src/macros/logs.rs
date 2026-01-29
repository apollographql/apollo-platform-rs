//! Log assertion and snapshot macros.

use std::fmt::Debug;

use opentelemetry::logs::Severity;
use opentelemetry_sdk::logs::in_memory_exporter::LogDataWithResource;

use crate::macros::helpers::{format_attr_not_found, format_type_mismatch};
use crate::ser::{AttributeMatcher, describe_any_value, expect_string_body};

/// An expected attribute for log assertion.
pub struct ExpectedAttr<'a> {
    pub key: &'a str,
    pub value: &'a dyn DynAttributeMatcher,
}

/// Object-safe wrapper for AttributeMatcher (logs use AnyValue).
pub trait DynAttributeMatcher: Debug {
    fn matches(&self, actual: &opentelemetry::logs::AnyValue) -> bool;
    fn expected_type(&self) -> &'static str;
}

impl<T: AttributeMatcher + Debug> DynAttributeMatcher for T {
    fn matches(&self, actual: &opentelemetry::logs::AnyValue) -> bool {
        self.matches_any_value(actual)
    }
    fn expected_type(&self) -> &'static str {
        AttributeMatcher::expected_type(self)
    }
}

/// Converts a `log::Level` to an OpenTelemetry `Severity`.
pub fn level_to_severity(level: log::Level) -> opentelemetry::logs::Severity {
    use opentelemetry::logs::Severity;
    match level {
        log::Level::Error => Severity::Error,
        log::Level::Warn => Severity::Warn,
        log::Level::Info => Severity::Info,
        log::Level::Debug => Severity::Debug,
        log::Level::Trace => Severity::Trace,
    }
}

/// Finds a log matching the message and optional severity.
pub fn find_log<'a>(
    logs: &'a [LogDataWithResource],
    msg: &str,
    severity: Option<Severity>,
) -> Option<&'a LogDataWithResource> {
    logs.iter().find(|l| {
        let body_matches = l.record.body().map(expect_string_body) == Some(msg);
        let severity_matches = severity
            .map(|s| l.record.severity_number() == Some(s))
            .unwrap_or(true);
        body_matches && severity_matches
    })
}

/// Checks if a log's attributes match all expected attributes.
pub fn log_attrs_match(log: &LogDataWithResource, attrs: &[ExpectedAttr<'_>]) -> bool {
    attrs.iter().all(|expected| {
        log.record
            .attributes_iter()
            .any(|(k, v)| k.as_str() == expected.key && expected.value.matches(v))
    })
}

/// Collects attribute mismatches for error reporting.
fn collect_log_attr_mismatches(
    log: &LogDataWithResource,
    attrs: &[ExpectedAttr<'_>],
) -> Vec<String> {
    let mut mismatches = Vec::new();
    for expected in attrs {
        if let Some((_, v)) = log
            .record
            .attributes_iter()
            .find(|(k, _)| k.as_str() == expected.key)
        {
            if !expected.value.matches(v) {
                mismatches.push(format_type_mismatch(
                    expected.key,
                    expected.value.expected_type(),
                    &expected.value,
                    &describe_any_value(v),
                ));
            }
        } else {
            mismatches.push(format_attr_not_found(expected.key));
        }
    }
    mismatches
}

/// Asserts a log exists with the given message, optional severity, and attributes.
///
/// Panics with detailed mismatch info if the log is found but attributes don't match.
pub fn assert_log_with_attrs(
    logs: &[LogDataWithResource],
    msg: &str,
    severity: Option<Severity>,
    level_for_error: Option<&dyn Debug>,
    attrs: &[ExpectedAttr<'_>],
) {
    let matching = find_log(logs, msg, severity).filter(|log| log_attrs_match(log, attrs));

    if matching.is_some() {
        return;
    }

    // Not found - provide detailed error
    if let Some(log) = find_log(logs, msg, severity) {
        let mismatches = collect_log_attr_mismatches(log, attrs);
        if !mismatches.is_empty() {
            match level_for_error {
                Some(level) => panic!(
                    "log {:?} with level {:?} found but attribute mismatch:\n{}",
                    msg,
                    level,
                    mismatches.join("\n")
                ),
                None => panic!(
                    "log {:?} found but attribute mismatch:\n{}",
                    msg,
                    mismatches.join("\n")
                ),
            }
        }
    }

    // List available logs for debugging
    let available: Vec<_> = logs
        .iter()
        .filter_map(|l| l.record.body().map(expect_string_body))
        .collect();

    match level_for_error {
        Some(level) => panic!(
            "expected log message {:?} with level {:?} not found in {:?}",
            msg, level, available
        ),
        None => panic!(
            "expected log message {:?} not found in {:?}",
            msg, available
        ),
    }
}

/// Asserts that a log with the given message exists in the context.
///
/// # Example
///
/// ```
/// use apollo_opentelemetry_test::{TelemetryContext, assert_log};
/// use log::info;
///
/// let ctx = TelemetryContext::new();
///
/// info!("hello");
///
/// // Assert by message
/// assert_log!(ctx, "hello");
///
/// // Assert by message and level
/// assert_log!(ctx, "hello", level = log::Level::Info);
/// ```
#[macro_export]
macro_rules! assert_log {
    ($ctx:expr, $msg:expr) => {{
        $crate::private::assert_log_with_attrs(&$ctx.logs(), $msg, None, None, &[]);
    }};
    ($ctx:expr, $msg:expr, level = $level:expr) => {{
        let severity = $crate::private::level_to_severity($level);
        $crate::private::assert_log_with_attrs(&$ctx.logs(), $msg, Some(severity), Some(&$level), &[]);
    }};
    ($ctx:expr, $msg:expr, $($key:expr => $value:expr),+ $(,)?) => {{
        use $crate::private::{ExpectedAttr, DynAttributeMatcher};
        let attrs: &[ExpectedAttr<'_>] = &[$(ExpectedAttr { key: $key, value: &$value as &dyn DynAttributeMatcher }),+];
        $crate::private::assert_log_with_attrs(&$ctx.logs(), $msg, None, None, attrs);
    }};
    ($ctx:expr, $msg:expr, level = $level:expr, $($key:expr => $value:expr),+ $(,)?) => {{
        use $crate::private::{ExpectedAttr, DynAttributeMatcher};
        let severity = $crate::private::level_to_severity($level);
        let attrs: &[ExpectedAttr<'_>] = &[$(ExpectedAttr { key: $key, value: &$value as &dyn DynAttributeMatcher }),+];
        $crate::private::assert_log_with_attrs(&$ctx.logs(), $msg, Some(severity), Some(&$level), attrs);
    }};
}

/// Asserts logs from the context against a file snapshot.
///
/// The snapshot name is automatically derived from the test function name.
/// Use this in `#[test]` functions to generate snapshot files for review.
#[macro_export]
macro_rules! assert_logs_snapshot {
    ($ctx:expr) => {{
        fn f() {}
        fn type_name_of<T>(_: T) -> &'static str {
            std::any::type_name::<T>()
        }
        let name = $crate::private::extract_test_name(type_name_of(f));
        let serializable: Vec<$crate::private::Log> = $ctx.logs().iter().map(Into::into).collect();
        $crate::insta::assert_yaml_snapshot!(name, serializable);
    }};
    ($name:expr, $ctx:expr) => {{
        let serializable: Vec<$crate::private::Log> = $ctx.logs().iter().map(Into::into).collect();
        $crate::insta::assert_yaml_snapshot!($name, serializable);
    }};
}

/// Asserts logs from the context against an inline snapshot.
///
/// # Example
///
/// ```
/// use apollo_opentelemetry_test::{TelemetryContext, assert_logs_snapshot_inline};
/// use log::info;
///
/// let ctx = TelemetryContext::new();
///
/// info!(target: "my_app", "hello");
///
/// assert_logs_snapshot_inline!(ctx, @r"
/// - level: Info
///   message: hello
///   target: my_app
/// ");
/// ```
#[macro_export]
macro_rules! assert_logs_snapshot_inline {
    ($ctx:expr, @$snapshot:literal) => {{
        let serializable: Vec<$crate::private::Log> =
            $ctx.logs().iter().map(Into::into).collect();
        $crate::insta::assert_yaml_snapshot!(serializable, @$snapshot);
    }};
}
