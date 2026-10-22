//! Verifies that a failed export logs one WARN per export attempt, from every processor kind that
//! exports on its own schedule, and that the WARN never carries the endpoint's credentials.
//!
//! Each test points an exporter at a port nothing listens on, using an endpoint with a username,
//! password, query token and fragment, so every export fails and every secret has a chance to leak.
//! The tests share one process-wide logger and tell their WARNs apart by that port, which the
//! endpoint also carries in its path because the WARN hides the host and port.

mod common;

use std::net::TcpListener;
use std::sync::Mutex;

use common::parse_config_with_vars;
use indoc::indoc;
use opentelemetry::logs::{LogRecord as _, Logger as _, LoggerProvider as _};
use opentelemetry::trace::{Tracer, TracerProvider as _};

use apollo_opentelemetry::TelemetryBuilder;

const SECRETS: [&str; 4] = ["agentuser", "p4ssw0rd", "s3cret", "frag"];

static WARNINGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct CaptureWarnings;

impl log::Log for CaptureWarnings {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            WARNINGS.lock().unwrap().push(record.args().to_string());
        }
    }

    fn flush(&self) {}
}

/// Installs the capturing logger once for this test binary.
fn capture_warnings() {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        log::set_boxed_logger(Box::new(CaptureWarnings)).unwrap();
        log::set_max_level(log::LevelFilter::Warn);
    });
}

/// Returns a port that refuses connections, and a credentialed endpoint URL pointing at it.
fn refused_endpoint() -> (u16, String) {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let endpoint =
        format!("http://agentuser:p4ssw0rd@127.0.0.1:{port}/v1/{port}?api-key=s3cret#frag");
    (port, endpoint)
}

/// Returns the export-failure WARNs logged for `port`, after checking none of them leaks a secret.
fn export_failure_warnings(signal: &str, port: u16) -> Vec<String> {
    let prefix =
        format!("otlp_http {signal} export failed (endpoint ****/v1/{port}?api-key=****#****)");
    let warnings: Vec<String> = WARNINGS
        .lock()
        .unwrap()
        .iter()
        .filter(|warning| warning.contains(&format!("/v1/{port}")))
        .cloned()
        .collect();
    for warning in &warnings {
        assert!(warning.starts_with(&prefix), "unexpected WARN: {warning}");
        for secret in SECRETS {
            assert!(!warning.contains(secret), "{secret} leaked: {warning}");
        }
    }
    warnings
}

fn export_spans(processor: &str, endpoint: &str, spans: usize) {
    let yaml = format!(
        indoc! {"
            tracer_provider:
              processors:
                - {}:
                    exporter:
                      otlp_http:
                        endpoint: ${{env.ENDPOINT}}
        "},
        processor
    );
    let config = parse_config_with_vars(&yaml, &[("ENDPOINT", endpoint)]);
    let telemetry = TelemetryBuilder::new(config).build().unwrap();
    let provider = telemetry.tracer_provider().unwrap().clone();
    let tracer = provider.tracer("test");
    for _ in 0..spans {
        tracer.in_span("op", |_cx| {});
    }
    let _ = provider.force_flush();
}

fn export_logs(processor: &str, endpoint: &str, records: usize) {
    let yaml = format!(
        indoc! {"
            logger_provider:
              processors:
                - {}:
                    exporter:
                      otlp_http:
                        endpoint: ${{env.ENDPOINT}}
        "},
        processor
    );
    let config = parse_config_with_vars(&yaml, &[("ENDPOINT", endpoint)]);
    let telemetry = TelemetryBuilder::new(config).build().unwrap();
    let provider = telemetry.logger_provider().unwrap().clone();
    let logger = provider.logger("test");
    for _ in 0..records {
        let mut record = logger.create_log_record();
        record.set_body("message".into());
        logger.emit(record);
    }
    let _ = provider.force_flush();
}

#[test]
fn simple_processor_warns_once_per_failed_span() {
    capture_warnings();
    let (port, endpoint) = refused_endpoint();

    export_spans("simple", &endpoint, 2);

    assert_eq!(export_failure_warnings("span", port).len(), 2);
}

#[test]
fn batch_processor_warns_once_per_failed_batch() {
    capture_warnings();
    let (port, endpoint) = refused_endpoint();

    export_spans("batch", &endpoint, 2);

    assert_eq!(export_failure_warnings("span", port).len(), 1);
}

#[test]
fn simple_log_processor_warns_once_per_failed_record() {
    capture_warnings();
    let (port, endpoint) = refused_endpoint();

    export_logs("simple", &endpoint, 2);

    assert_eq!(export_failure_warnings("log", port).len(), 2);
}

#[test]
fn batch_log_processor_warns_once_per_failed_batch() {
    capture_warnings();
    let (port, endpoint) = refused_endpoint();

    export_logs("batch", &endpoint, 2);

    assert_eq!(export_failure_warnings("log", port).len(), 1);
}
