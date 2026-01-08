//! Log assertion and snapshot macros.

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
        let logs = $ctx.logs();
        let has_match = logs.iter().any(|l| {
            l.record.body().map(|b| $crate::private::expect_string_body(b)) == Some($msg)
        });
        assert!(
            has_match,
            "expected log message {:?} not found in {:?}",
            $msg,
            logs.iter()
                .filter_map(|l| l.record.body().map(|b| $crate::private::expect_string_body(b)))
                .collect::<Vec<_>>()
        );
    }};
    ($ctx:expr, $msg:expr, level = $level:expr) => {{
        use opentelemetry::logs::Severity;
        let logs = $ctx.logs();
        let expected_severity = match $level {
            log::Level::Error => Severity::Error,
            log::Level::Warn => Severity::Warn,
            log::Level::Info => Severity::Info,
            log::Level::Debug => Severity::Debug,
            log::Level::Trace => Severity::Trace,
        };
        let has_match = logs.iter().any(|l| {
            l.record.body().map(|b| $crate::private::expect_string_body(b)) == Some($msg)
                && l.record.severity_number() == Some(expected_severity)
        });
        assert!(
            has_match,
            "expected log message {:?} with level {:?} not found",
            $msg,
            $level
        );
    }};
    ($ctx:expr, $msg:expr, $($key:expr => $value:expr),+ $(,)?) => {{
        use $crate::private::AttributeMatcher;
        let logs = $ctx.logs();
        let matching = logs.iter().find(|l| {
            l.record.body().map(|b| $crate::private::expect_string_body(b)) == Some($msg) && {
                $(l.record.attributes_iter().any(|(k, v)| k.as_str() == $key && $value.matches_any_value(v)) &&)+ true
            }
        });
        if matching.is_none() {
            // Find log by message to provide detailed type mismatch info
            if let Some(log) = logs.iter().find(|l| {
                l.record.body().map(|b| $crate::private::expect_string_body(b)) == Some($msg)
            }) {
                let mut mismatches = Vec::new();
                $(
                    if let Some((_, v)) = log.record.attributes_iter().find(|(k, _)| k.as_str() == $key) {
                        if !$value.matches_any_value(v) {
                            mismatches.push(format!(
                                "  {}: expected {} with value {:?}, got {}",
                                $key,
                                $value.expected_type(),
                                $value,
                                $crate::private::describe_any_value(v)
                            ));
                        }
                    } else {
                        mismatches.push(format!("  {}: attribute not found", $key));
                    }
                )+
                if !mismatches.is_empty() {
                    panic!(
                        "log {:?} found but attribute mismatch:\n{}",
                        $msg,
                        mismatches.join("\n")
                    );
                }
            }
            panic!(
                "expected log message {:?} not found",
                $msg
            );
        }
    }};
    ($ctx:expr, $msg:expr, level = $level:expr, $($key:expr => $value:expr),+ $(,)?) => {{
        use opentelemetry::logs::Severity;
        use $crate::private::AttributeMatcher;
        let logs = $ctx.logs();
        let expected_severity = match $level {
            log::Level::Error => Severity::Error,
            log::Level::Warn => Severity::Warn,
            log::Level::Info => Severity::Info,
            log::Level::Debug => Severity::Debug,
            log::Level::Trace => Severity::Trace,
        };
        let matching = logs.iter().find(|l| {
            l.record.body().map(|b| $crate::private::expect_string_body(b)) == Some($msg)
                && l.record.severity_number() == Some(expected_severity)
                && {
                    $(l.record.attributes_iter().any(|(k, v)| k.as_str() == $key && $value.matches_any_value(v)) &&)+ true
                }
        });
        if matching.is_none() {
            // Find log by message and level to provide detailed type mismatch info
            if let Some(log) = logs.iter().find(|l| {
                l.record.body().map(|b| $crate::private::expect_string_body(b)) == Some($msg)
                    && l.record.severity_number() == Some(expected_severity)
            }) {
                let mut mismatches = Vec::new();
                $(
                    if let Some((_, v)) = log.record.attributes_iter().find(|(k, _)| k.as_str() == $key) {
                        if !$value.matches_any_value(v) {
                            mismatches.push(format!(
                                "  {}: expected {} with value {:?}, got {}",
                                $key,
                                $value.expected_type(),
                                $value,
                                $crate::private::describe_any_value(v)
                            ));
                        }
                    } else {
                        mismatches.push(format!("  {}: attribute not found", $key));
                    }
                )+
                if !mismatches.is_empty() {
                    panic!(
                        "log {:?} with level {:?} found but attribute mismatch:\n{}",
                        $msg,
                        $level,
                        mismatches.join("\n")
                    );
                }
            }
            panic!(
                "expected log message {:?} with level {:?} not found",
                $msg,
                $level
            );
        }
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
        let name = type_name_of(f);
        let name = &name[..name.len() - 3];
        let name = name.rsplit("::").next().unwrap_or(name);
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
