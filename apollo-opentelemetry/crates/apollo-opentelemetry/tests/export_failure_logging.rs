//! Verifies that an exporter logs one WARN when its exports start failing and one INFO when they
//! succeed again, from `simple` and `batch` processors, and that neither line carries the
//! endpoint's credentials.
//!
//! Most tests point an exporter at a port nothing listens on, using an endpoint with a username,
//! password, query token and fragment, so every export fails and every secret has a chance to leak.
//! The tests share one process-wide logger and tell their lines apart by that port, which the
//! endpoint also carries in its path because the log line hides the host and port.

mod common;

use std::net::TcpListener;
use std::sync::Mutex;

use common::{MockOtlpReceiver, parse_config_with_vars};
use indoc::indoc;
use log::Level;
use opentelemetry::logs::{LogRecord as _, Logger as _, LoggerProvider as _};
use opentelemetry::trace::{Tracer, TracerProvider as _};

use apollo_opentelemetry::TelemetryBuilder;

const EXPORT_FAILURE_TARGET: &str = "apollo_opentelemetry::export_failure";
const SECRETS: [&str; 4] = ["agentuser", "p4ssw0rd", "s3cret", "frag"];

static RECORDS: Mutex<Vec<(Level, String)>> = Mutex::new(Vec::new());

struct CaptureExportFailures;

impl log::Log for CaptureExportFailures {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.target() == EXPORT_FAILURE_TARGET
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            RECORDS
                .lock()
                .unwrap()
                .push((record.level(), record.args().to_string()));
        }
    }

    fn flush(&self) {}
}

/// Installs the capturing logger once for this test binary.
fn capture_export_failures() {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        log::set_boxed_logger(Box::new(CaptureExportFailures)).unwrap();
        log::set_max_level(log::LevelFilter::Info);
    });
}

/// Returns the levels of the captured lines whose text contains `marker`, in the order logged.
fn levels_containing(marker: &str) -> Vec<Level> {
    RECORDS
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, message)| message.contains(marker))
        .map(|(level, _)| *level)
        .collect()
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
    let warnings: Vec<String> = RECORDS
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, message)| message.contains(&format!("/v1/{port}")))
        .map(|(_, message)| message.clone())
        .collect();
    for warning in &warnings {
        assert!(warning.starts_with(&prefix), "unexpected WARN: {warning}");
        for secret in SECRETS {
            assert!(!warning.contains(secret), "{secret} leaked: {warning}");
        }
    }
    warnings
}

/// Builds telemetry from `yaml`, whose `${env.ENDPOINT}` is `endpoint`, and ends `spans` spans.
fn export_spans(yaml: &str, endpoint: &str, spans: usize) {
    let config = parse_config_with_vars(yaml, &[("ENDPOINT", endpoint)]);
    let telemetry = TelemetryBuilder::new(config).build().unwrap();
    let provider = telemetry.tracer_provider().unwrap().clone();
    let tracer = provider.tracer("test");
    for _ in 0..spans {
        tracer.in_span("op", |_cx| {});
    }
    let _ = provider.force_flush();
}

/// Builds telemetry from `yaml`, whose `${env.ENDPOINT}` is `endpoint`, and emits `records` log
/// records.
fn export_logs(yaml: &str, endpoint: &str, records: usize) {
    let config = parse_config_with_vars(yaml, &[("ENDPOINT", endpoint)]);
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
fn simple_processor_warns_once_while_spans_keep_failing() {
    capture_export_failures();
    let (port, endpoint) = refused_endpoint();

    export_spans(
        indoc! {"
            tracer_provider:
              processors:
                - simple:
                    exporter:
                      otlp_http:
                        endpoint: ${env.ENDPOINT}
        "},
        &endpoint,
        2,
    );

    assert_eq!(export_failure_warnings("span", port).len(), 1);
}

#[test]
fn batch_processor_warns_once_for_a_failed_batch() {
    capture_export_failures();
    let (port, endpoint) = refused_endpoint();

    export_spans(
        indoc! {"
            tracer_provider:
              processors:
                - batch:
                    exporter:
                      otlp_http:
                        endpoint: ${env.ENDPOINT}
        "},
        &endpoint,
        2,
    );

    assert_eq!(export_failure_warnings("span", port).len(), 1);
}

#[test]
fn simple_log_processor_warns_once_while_records_keep_failing() {
    capture_export_failures();
    let (port, endpoint) = refused_endpoint();

    export_logs(
        indoc! {"
            logger_provider:
              processors:
                - simple:
                    exporter:
                      otlp_http:
                        endpoint: ${env.ENDPOINT}
        "},
        &endpoint,
        2,
    );

    assert_eq!(export_failure_warnings("log", port).len(), 1);
}

#[test]
fn batch_log_processor_warns_once_for_a_failed_batch() {
    capture_export_failures();
    let (port, endpoint) = refused_endpoint();

    export_logs(
        indoc! {"
            logger_provider:
              processors:
                - batch:
                    exporter:
                      otlp_http:
                        endpoint: ${env.ENDPOINT}
        "},
        &endpoint,
        2,
    );

    assert_eq!(export_failure_warnings("log", port).len(), 1);
}

#[test]
fn simple_processor_logs_recovery_then_warns_on_the_next_outage() {
    capture_export_failures();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let receiver = rt.block_on(MockOtlpReceiver::spawn_http());
    let config = parse_config_with_vars(
        indoc! {"
            tracer_provider:
              processors:
                - simple:
                    exporter:
                      otlp_http:
                        endpoint: ${env.ENDPOINT}
        "},
        &[("ENDPOINT", &receiver.endpoint())],
    );
    // Built outside the runtime: the OTLP HTTP exporter uses a blocking reqwest client, which
    // panics when constructed inside one.
    let telemetry = TelemetryBuilder::new(config).build().unwrap();
    let tracer = telemetry.tracer_provider().unwrap().tracer("test");
    let end_span = || tracer.in_span("op", |_cx| {});

    receiver.set_response_status(500);
    end_span();
    end_span();
    receiver.set_response_status(200);
    end_span();
    end_span();
    receiver.set_response_status(500);
    end_span();

    // This endpoint has no path, so only this test's lines contain `(endpoint ****)`; the other
    // tests' endpoints all carry `/v1/{port}`.
    assert_eq!(
        levels_containing("(endpoint ****)"),
        [Level::Warn, Level::Info, Level::Warn]
    );
}
