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
