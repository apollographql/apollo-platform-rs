//! Pretty formatting for log records.

use std::time::SystemTime;

use opentelemetry::logs::Severity;
use opentelemetry::{InstrumentationScope, Key};
use opentelemetry_sdk::logs::SdkLogRecord;
use owo_colors::Style;

use crate::pretty::{dimmed, format_any_value, format_system_time, styled};
use crate::writer::SharedWriter;

pub(crate) fn print_log_record(
    writer: &SharedWriter,
    record: &SdkLogRecord,
    scope: &InstrumentationScope,
    use_color: bool,
) {
    let message = record.body().map(format_any_value).unwrap_or_default();
    let scope_name = scope.name();
    let target = record.target().map(|t| t.to_string()).unwrap_or_default();

    let mut code_namespace: Option<String> = None;
    let mut code_filepath: Option<String> = None;
    let mut code_lineno: Option<String> = None;
    let attrs: Vec<(Key, String)> = record
        .attributes_iter()
        .filter_map(|(k, v)| match k.as_str() {
            // Code location attributes are extracted and rendered in a structured way
            // (module before message, file:line as a suffix) rather than as raw key=value pairs.
            // opentelemetry-appender-tracing keys (older semconv)
            "code.namespace" => {
                code_namespace = Some(format_any_value(v));
                None
            }
            "code.filepath" => {
                code_filepath = Some(format_any_value(v));
                None
            }
            "code.lineno" => {
                code_lineno = Some(format_any_value(v));
                None
            }
            // Suppress opentelemetry-appender-tracing `code.filename` duplicates `code.filepath`
            "code.filename" => None,
            // opentelemetry-appender-log keys (newer semconv)
            "code.function.name" => {
                code_namespace.get_or_insert_with(|| format_any_value(v));
                None
            }
            "code.file.path" => {
                code_filepath.get_or_insert_with(|| format_any_value(v));
                None
            }
            "code.line.number" => {
                code_lineno.get_or_insert_with(|| format_any_value(v));
                None
            }
            _ => Some((k.clone(), format_any_value(v))),
        })
        .collect();

    let time_str = dimmed(&format_system_time(SystemTime::now()), use_color);

    let severity = record.severity_number();
    let (level_name, level_style) = match severity {
        Some(Severity::Error | Severity::Error2 | Severity::Error3 | Severity::Error4) => {
            ("ERROR", Style::new().red().bold())
        }
        Some(Severity::Warn | Severity::Warn2 | Severity::Warn3 | Severity::Warn4) => {
            ("WARN", Style::new().yellow().bold())
        }
        Some(Severity::Info | Severity::Info2 | Severity::Info3 | Severity::Info4) => {
            ("INFO", Style::new().green())
        }
        Some(Severity::Debug | Severity::Debug2 | Severity::Debug3 | Severity::Debug4) => {
            ("DEBUG", Style::new().blue())
        }
        Some(Severity::Trace | Severity::Trace2 | Severity::Trace3 | Severity::Trace4) => {
            ("TRACE", Style::new().dimmed())
        }
        Some(Severity::Fatal | Severity::Fatal2 | Severity::Fatal3 | Severity::Fatal4) => {
            ("FATAL", Style::new().red().bold())
        }
        None => ("LOG", Style::new()),
    };
    let level_tag = format!("[{level_name}]");
    let level_str = styled(&level_tag, level_style, use_color);

    let attrs_str = format_log_attributes(&attrs, use_color);

    let location_str = match (code_filepath.as_deref(), code_lineno.as_deref()) {
        (Some(fp), Some(line)) => dimmed(&format!("  {fp}:{line}"), use_color),
        (Some(fp), None) => dimmed(&format!("  {fp}"), use_color),
        (None, Some(line)) => dimmed(&format!("  :{line}"), use_color),
        (None, None) => String::new(),
    };

    // Build the output: <time> [LEVEL] <scope?>, <target?>, <module?>, <message>, <attrs>  <filepath:lineno?>
    let mut parts = Vec::new();
    if !scope_name.is_empty() {
        parts.push(dimmed(scope_name, use_color));
    }
    if !target.is_empty() {
        parts.push(dimmed(&target, use_color));
    }
    if let Some(ns) = &code_namespace {
        parts.push(dimmed(ns, use_color));
    }
    parts.push(message);

    let info_str = parts.join(", ");
    let line = format!("{time_str} {level_str} {info_str}{attrs_str}{location_str}");
    writer.print_line(&line);
}

fn format_log_attributes(attrs: &[(Key, String)], use_color: bool) -> String {
    use owo_colors::OwoColorize;
    use owo_colors::Stream::Stdout;

    if attrs.is_empty() {
        return String::new();
    }

    let formatted: Vec<String> = attrs
        .iter()
        .map(|(k, v)| {
            let key = if use_color {
                k.as_str()
                    .if_supports_color(Stdout, |s| s.yellow())
                    .to_string()
            } else {
                k.to_string()
            };
            format!("{key}={v}")
        })
        .collect();

    format!(", {}", formatted.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{create_test_writer, get_output};
    use insta::assert_snapshot;
    use opentelemetry::logs::{LogRecord, Logger, LoggerProvider, Severity};
    use opentelemetry_sdk::logs::SdkLoggerProvider;

    #[test]
    fn format_log_attributes() {
        // Empty
        assert_snapshot!(super::format_log_attributes(&[], false), @"");

        // Single
        let attrs = vec![(Key::new("key"), "value".to_string())];
        assert_snapshot!(super::format_log_attributes(&attrs, false), @", key=value");

        // Multiple
        let attrs = vec![
            (Key::new("a"), "1".to_string()),
            (Key::new("b"), "2".to_string()),
        ];
        assert_snapshot!(super::format_log_attributes(&attrs, false), @", a=1, b=2");
    }

    #[test]
    fn log_without_code_location() {
        let provider = SdkLoggerProvider::builder().build();
        let logger = provider.logger("my-service");
        let mut record = logger.create_log_record();
        record.set_severity_number(Severity::Info);
        record.set_body("hello world".into());

        let scope = InstrumentationScope::builder("my-service").build();
        let (writer, buffer) = create_test_writer();
        print_log_record(&writer, &record, &scope, false);

        assert_snapshot!(get_output(&buffer), @" [INFO] my-service, hello world");
    }

    #[test]
    fn log_with_code_location_attributes() {
        let provider = SdkLoggerProvider::builder().build();
        let logger = provider.logger("my-service");
        let mut record = logger.create_log_record();
        record.set_severity_number(Severity::Warn);
        record.set_body("something went wrong".into());
        record.add_attribute("code.namespace", "my_crate::module");
        record.add_attribute("code.filepath", "src/module.rs");
        record.add_attribute("code.lineno", 42i64);

        let scope = InstrumentationScope::builder("my-service").build();
        let (writer, buffer) = create_test_writer();
        print_log_record(&writer, &record, &scope, false);

        assert_snapshot!(get_output(&buffer), @" [WARN] my-service, my_crate::module, something went wrong  src/module.rs:42");
    }

    #[test]
    fn log_with_all_code_location_attributes() {
        // code.filename is suppressed as redundant with code.filepath; other attrs still appear
        let provider = SdkLoggerProvider::builder().build();
        let logger = provider.logger("my-service");
        let mut record = logger.create_log_record();
        record.set_severity_number(Severity::Debug);
        record.set_body("connecting".into());
        record.add_attribute("code.namespace", "my_crate::db");
        record.add_attribute("code.filepath", "src/db.rs");
        record.add_attribute("code.filename", "db.rs");
        record.add_attribute("code.lineno", 7i64);
        record.add_attribute("host", "localhost");

        let scope = InstrumentationScope::builder("my-service").build();
        let (writer, buffer) = create_test_writer();
        print_log_record(&writer, &record, &scope, false);

        assert_snapshot!(get_output(&buffer), @" [DEBUG] my-service, my_crate::db, connecting, host=localhost  src/db.rs:7");
    }

    #[test]
    fn log_with_new_semconv_code_location_attributes() {
        // opentelemetry-appender-log uses newer semconv key names
        let provider = SdkLoggerProvider::builder().build();
        let logger = provider.logger("my-service");
        let mut record = logger.create_log_record();
        record.set_severity_number(Severity::Info);
        record.set_body("handling request".into());
        record.add_attribute("code.function.name", "my_crate::handler");
        record.add_attribute("code.file.path", "src/handler.rs");
        record.add_attribute("code.line.number", 15i64);

        let scope = InstrumentationScope::builder("my-service").build();
        let (writer, buffer) = create_test_writer();
        print_log_record(&writer, &record, &scope, false);

        assert_snapshot!(get_output(&buffer), @" [INFO] my-service, my_crate::handler, handling request  src/handler.rs:15");
    }
}
