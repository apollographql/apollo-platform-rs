//! Shared helper functions for assertion macros.

/// Extracts the test function name from a type name string.
///
/// Used in snapshot macros with the `fn f() {}` pattern to derive snapshot names.
/// The input is expected to be `std::any::type_name::<typeof(f)>()` where `f` is
/// a function defined inside the test function.
pub fn extract_test_name(full_type_name: &str) -> &str {
    // Strip the "::f" suffix (3 chars)
    let name = &full_type_name[..full_type_name.len() - 3];
    // Get the last segment (the test function name)
    name.rsplit("::").next().unwrap_or(name)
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
