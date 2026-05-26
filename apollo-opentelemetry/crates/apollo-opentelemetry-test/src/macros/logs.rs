//! Log assertion and snapshot macros.

use std::fmt::Debug;

use opentelemetry::logs::Severity;
use opentelemetry_sdk::logs::in_memory_exporter::LogDataWithResource;

use super::value_match::{describe_any_value, expect_string_body};
use super::{ExpectedAttr, format_attr_not_found, format_type_mismatch};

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

/// How to match log message bodies.
#[derive(Debug, Clone, Copy)]
pub enum MessageMatch<'a> {
    /// Match the exact message.
    Exact(&'a str),
    /// Match if the message contains the substring.
    Contains(&'a str),
}

impl MessageMatch<'_> {
    /// Check if this matcher matches the given body.
    pub fn matches(&self, body: &str) -> bool {
        match self {
            MessageMatch::Exact(expected) => body == *expected,
            MessageMatch::Contains(substring) => body.contains(substring),
        }
    }

    /// Get the pattern for error messages.
    pub fn pattern(&self) -> &str {
        match self {
            MessageMatch::Exact(s) | MessageMatch::Contains(s) => s,
        }
    }

    /// Get description for error messages.
    pub fn description(&self) -> &'static str {
        match self {
            MessageMatch::Exact(_) => "message",
            MessageMatch::Contains(_) => "message containing",
        }
    }
}

/// Finds a log matching the message pattern and optional severity.
pub fn find_log<'a>(
    logs: &'a [LogDataWithResource],
    msg: MessageMatch<'_>,
    severity: Option<Severity>,
) -> Option<&'a LogDataWithResource> {
    logs.iter().find(|l| {
        let body_matches = l
            .record
            .body()
            .map(expect_string_body)
            .is_some_and(|body| msg.matches(body));
        let severity_matches = severity
            .map(|s| l.record.severity_number() == Some(s))
            .unwrap_or(true);
        body_matches && severity_matches
    })
}

/// Checks if a log's attributes match all expected attributes.
pub fn log_attrs_match(log: &LogDataWithResource, attrs: &[ExpectedAttr<'_>]) -> bool {
    attrs.iter().all(|expected| {
        if expected.value.requires_absent() {
            log.record
                .attributes_iter()
                .all(|(k, _)| k.as_str() != expected.key)
        } else {
            log.record
                .attributes_iter()
                .any(|(k, v)| k.as_str() == expected.key && expected.value.matches_any_value(v))
        }
    })
}

/// Collects attribute mismatches for error reporting.
fn collect_log_attr_mismatches(
    log: &LogDataWithResource,
    attrs: &[ExpectedAttr<'_>],
) -> Vec<String> {
    let mut mismatches = Vec::new();
    for expected in attrs {
        let actual = log
            .record
            .attributes_iter()
            .find(|(k, _)| k.as_str() == expected.key);
        if expected.value.requires_absent() {
            if let Some((_, v)) = actual {
                mismatches.push(format!(
                    "  {}: expected absent, got {}",
                    expected.key,
                    describe_any_value(v),
                ));
            }
        } else if let Some((_, v)) = actual {
            if !expected.value.matches_any_value(v) {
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

/// Asserts a log exists matching the pattern, optional severity, and attributes.
///
/// Panics with detailed mismatch info if the log is found but attributes don't match.
pub fn assert_log_with_attrs(
    logs: &[LogDataWithResource],
    msg: MessageMatch<'_>,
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
                    "log {} {:?} with level {:?} found but attribute mismatch:\n{}",
                    msg.description(),
                    msg.pattern(),
                    level,
                    mismatches.join("\n")
                ),
                None => panic!(
                    "log {} {:?} found but attribute mismatch:\n{}",
                    msg.description(),
                    msg.pattern(),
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
            "expected log {} {:?} with level {:?} not found in {:?}",
            msg.description(),
            msg.pattern(),
            level,
            available
        ),
        None => panic!(
            "expected log {} {:?} not found in {:?}",
            msg.description(),
            msg.pattern(),
            available
        ),
    }
}

/// Asserts that a log with the given exact message exists in the context.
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
        $crate::private::assert_log_with_attrs(&$ctx.logs(), $crate::private::MessageMatch::Exact($msg), None, None, &[]);
    }};
    ($ctx:expr, $msg:expr, level = $level:expr) => {{
        let severity = $crate::private::level_to_severity($level);
        $crate::private::assert_log_with_attrs(&$ctx.logs(), $crate::private::MessageMatch::Exact($msg), Some(severity), Some(&$level), &[]);
    }};
    ($ctx:expr, $msg:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::private::{ExpectedAttr, AttributeMatcher};
        let attrs: &[ExpectedAttr<'_>] = &[$(ExpectedAttr { key: $key, value: &$value as &dyn AttributeMatcher }),+];
        $crate::private::assert_log_with_attrs(&$ctx.logs(), $crate::private::MessageMatch::Exact($msg), None, None, attrs);
    }};
    ($ctx:expr, $msg:expr, level = $level:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::private::{ExpectedAttr, AttributeMatcher};
        let severity = $crate::private::level_to_severity($level);
        let attrs: &[ExpectedAttr<'_>] = &[$(ExpectedAttr { key: $key, value: &$value as &dyn AttributeMatcher }),+];
        $crate::private::assert_log_with_attrs(&$ctx.logs(), $crate::private::MessageMatch::Exact($msg), Some(severity), Some(&$level), attrs);
    }};
}

/// Asserts that a log containing the given substring exists in the context.
///
/// # Example
///
/// ```
/// use apollo_opentelemetry_test::{TelemetryContext, assert_log_contains};
/// use log::info;
///
/// let ctx = TelemetryContext::new();
///
/// info!(user_id = 123; "hello world");
///
/// // Assert by substring
/// assert_log_contains!(ctx, "hello");
///
/// // Assert by substring and level
/// assert_log_contains!(ctx, "hello", level = log::Level::Info);
///
/// // Assert by substring and attributes
/// assert_log_contains!(ctx, "hello", "user_id" = 123i64);
///
/// // Assert by substring, level, and attributes
/// assert_log_contains!(ctx, "hello", level = log::Level::Info, "user_id" = 123i64);
/// ```
#[macro_export]
macro_rules! assert_log_contains {
    ($ctx:expr, $msg:expr) => {{
        $crate::private::assert_log_with_attrs(&$ctx.logs(), $crate::private::MessageMatch::Contains($msg), None, None, &[]);
    }};
    ($ctx:expr, $msg:expr, level = $level:expr) => {{
        let severity = $crate::private::level_to_severity($level);
        $crate::private::assert_log_with_attrs(&$ctx.logs(), $crate::private::MessageMatch::Contains($msg), Some(severity), Some(&$level), &[]);
    }};
    ($ctx:expr, $msg:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::private::{ExpectedAttr, AttributeMatcher};
        let attrs: &[ExpectedAttr<'_>] = &[$(ExpectedAttr { key: $key, value: &$value as &dyn AttributeMatcher }),+];
        $crate::private::assert_log_with_attrs(&$ctx.logs(), $crate::private::MessageMatch::Contains($msg), None, None, attrs);
    }};
    ($ctx:expr, $msg:expr, level = $level:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::private::{ExpectedAttr, AttributeMatcher};
        let severity = $crate::private::level_to_severity($level);
        let attrs: &[ExpectedAttr<'_>] = &[$(ExpectedAttr { key: $key, value: &$value as &dyn AttributeMatcher }),+];
        $crate::private::assert_log_with_attrs(&$ctx.logs(), $crate::private::MessageMatch::Contains($msg), Some(severity), Some(&$level), attrs);
    }};
}

/// Asserts logs from the context against a snapshot.
///
/// # Examples
///
/// File snapshot (auto-named from test function):
///
/// ```no_run
/// use apollo_opentelemetry_test::{TelemetryContext, assert_logs_snapshot};
/// use log::info;
///
/// let ctx = TelemetryContext::new();
/// info!(target: "my_app", "hello");
///
/// assert_logs_snapshot!(ctx);
/// ```
///
/// File snapshot with explicit name:
///
/// ```no_run
/// use apollo_opentelemetry_test::{TelemetryContext, assert_logs_snapshot};
/// use log::info;
///
/// let ctx = TelemetryContext::new();
/// info!(target: "my_app", "hello");
///
/// assert_logs_snapshot!("my_snapshot_name", ctx);
/// ```
///
/// Inline snapshot:
///
/// ```
/// use apollo_opentelemetry_test::{TelemetryContext, assert_logs_snapshot};
/// use log::info;
///
/// let ctx = TelemetryContext::new();
/// info!(target: "my_app", "hello");
///
/// assert_logs_snapshot!(ctx, @r"
/// - level: Info
///   message: hello
///   target: my_app
/// ");
/// ```
#[macro_export]
macro_rules! assert_logs_snapshot {
    // Inline snapshot
    ($ctx:expr, @$snapshot:literal) => {{
        let serializable: Vec<$crate::private::Log> =
            $ctx.logs().iter().map(Into::into).collect();
        $crate::insta::assert_yaml_snapshot!(serializable, @$snapshot);
    }};
    // Named file snapshot
    ($name:expr, $ctx:expr) => {{
        let serializable: Vec<$crate::private::Log> =
            $ctx.logs().iter().map(Into::into).collect();
        $crate::insta::assert_yaml_snapshot!($name, serializable);
    }};
    // Auto-named file snapshot (derives name from test function)
    ($ctx:expr) => {{
        let serializable: Vec<$crate::private::Log> =
            $ctx.logs().iter().map(Into::into).collect();
        let name = $crate::stdext::function_name!().rsplit("::").next().unwrap();
        $crate::insta::assert_yaml_snapshot!(name, serializable);
    }};
}
