//! Integration tests verifying the health indicator telemetry contract.
//!
//! Each test creates a `TelemetryContext` before any indicators so that
//! instrument creation is captured by the isolated test meter provider.

use std::time::Duration;

use apollo_configuration::parse_yaml;
use apollo_healthcheck::config::HealthEndpointsConfig;
use apollo_healthcheck::{HealthEndpoints, LivenessSignal, ReadinessSignal, StartupLatch};
use apollo_opentelemetry_test::private::Log;
use apollo_opentelemetry_test::{TelemetryContext, assert_log, assert_metric};
use http::Request;
use tower::Service as _;

fn default_config() -> HealthEndpointsConfig {
    parse_yaml("{}", &Default::default()).unwrap()
}

fn count_logs(
    ctx: &TelemetryContext,
    message: &str,
    indicator_name: &str,
    indicator_type: &str,
) -> usize {
    ctx.logs()
        .iter()
        .map(Log::from)
        .filter(|log| {
            log.message == message
                && log
                    .attributes
                    .get("apollo.health.indicator.name")
                    .is_some_and(|value| value == indicator_name)
                && log
                    .attributes
                    .get("apollo.health.indicator.type")
                    .is_some_and(|value| value == indicator_type)
        })
        .count()
}

// --- Readiness indicator ---

#[test]
fn readiness_unhealthy_transition_increments_transitions_counter() {
    let ctx = TelemetryContext::new();
    let (signal, indicator) = ReadinessSignal::pair("backpressure");

    signal.report_unhealthy("HTTP 503 Service Unavailable");
    indicator.status();

    assert_metric!(
        ctx,
        "apollo.health.indicator.transitions",
        "apollo.health.indicator.name" = "backpressure",
        "apollo.health.indicator.type" = "readiness",
        "apollo.health.indicator.state.from" = "healthy",
        "apollo.health.indicator.state.to" = "unhealthy",
    );
}

#[test]
fn readiness_unhealthy_transition_sets_unhealthy_counter() {
    let ctx = TelemetryContext::new();
    let (signal, indicator) = ReadinessSignal::pair("backpressure");

    signal.report_unhealthy("queue depth exceeded");
    indicator.status();

    assert_metric!(
        ctx,
        "apollo.health.indicator.states",
        value: 1_i64,
        "apollo.health.indicator.name" = "backpressure",
        "apollo.health.indicator.type" = "readiness",
        "apollo.health.indicator.state" = "unhealthy",
    );
}

#[test]
fn readiness_unhealthy_counter_cleared_on_recovery() {
    let ctx = TelemetryContext::new();
    let (signal, indicator) = ReadinessSignal::pair("backpressure");

    signal.report_unhealthy("boom");
    indicator.status();
    signal.clear();
    indicator.status();

    assert_metric!(
        ctx,
        "apollo.health.indicator.states",
        value: 0_i64,
        "apollo.health.indicator.name" = "backpressure",
        "apollo.health.indicator.type" = "readiness",
        "apollo.health.indicator.state" = "unhealthy",
    );
}

#[test]
fn readiness_warn_log_on_unhealthy() {
    let ctx = TelemetryContext::new();
    let (signal, indicator) = ReadinessSignal::pair("backpressure");

    signal.report_unhealthy("HTTP 503 Service Unavailable");
    indicator.status();

    assert_log!(
        ctx,
        "indicator unhealthy",
        level = log::Level::Warn,
        "apollo.health.indicator.name" = "backpressure",
        "apollo.health.indicator.type" = "readiness",
        "apollo.health.indicator.reason" = "HTTP 503 Service Unavailable",
    );
}

#[test]
fn readiness_repeated_unhealthy_status_deduplicates_transition_telemetry() {
    let ctx = TelemetryContext::new();
    let (signal, indicator) = ReadinessSignal::pair("backpressure");

    signal.report_unhealthy("queue depth exceeded");
    indicator.status();
    indicator.status();

    assert_metric!(
        ctx,
        "apollo.health.indicator.transitions",
        value: 1,
        "apollo.health.indicator.name" = "backpressure",
        "apollo.health.indicator.type" = "readiness",
        "apollo.health.indicator.state.from" = "healthy",
        "apollo.health.indicator.state.to" = "unhealthy",
    );
    assert_eq!(
        count_logs(&ctx, "indicator unhealthy", "backpressure", "readiness"),
        1
    );
}

#[test]
fn readiness_explicit_recovery_increments_transitions_counter() {
    let ctx = TelemetryContext::new();
    let (signal, indicator) = ReadinessSignal::pair("backpressure");

    signal.report_unhealthy("boom");
    indicator.status();
    signal.clear();
    indicator.status();

    assert_metric!(
        ctx,
        "apollo.health.indicator.transitions",
        "apollo.health.indicator.name" = "backpressure",
        "apollo.health.indicator.type" = "readiness",
        "apollo.health.indicator.state.from" = "unhealthy",
        "apollo.health.indicator.state.to" = "healthy",
    );
}

#[test]
fn readiness_info_log_on_explicit_recovery() {
    let ctx = TelemetryContext::new();
    let (signal, indicator) = ReadinessSignal::pair("backpressure");

    signal.report_unhealthy("boom");
    indicator.status();
    signal.clear();
    indicator.status();

    assert_log!(
        ctx,
        "indicator recovered",
        level = log::Level::Info,
        "apollo.health.indicator.name" = "backpressure",
        "apollo.health.indicator.type" = "readiness",
        "apollo.health.indicator.recovery_method" = "explicit",
    );
}

#[test]
fn readiness_info_log_on_ttl_recovery() {
    let ctx = TelemetryContext::new();
    // Short TTL so recovery happens after a brief sleep.
    let (signal, indicator) =
        ReadinessSignal::pair_with_ttl("backpressure", Duration::from_millis(30));

    signal.report_unhealthy("overloaded");
    indicator.status(); // unhealthy — TTL has not yet elapsed

    std::thread::sleep(Duration::from_millis(60));
    indicator.status(); // healthy — TTL elapsed, recovery.method = "ttl"

    assert_log!(
        ctx,
        "indicator recovered",
        level = log::Level::Info,
        "apollo.health.indicator.name" = "backpressure",
        "apollo.health.indicator.type" = "readiness",
        "apollo.health.indicator.recovery_method" = "ttl",
    );
}

// --- Liveness indicator ---

#[test]
fn liveness_unhealthy_transition_increments_transitions_counter() {
    let ctx = TelemetryContext::new();
    let (signal, indicator) = LivenessSignal::pair("process");

    signal.set_unhealthy("deadlock detected");
    indicator.status();

    assert_metric!(
        ctx,
        "apollo.health.indicator.transitions",
        "apollo.health.indicator.name" = "process",
        "apollo.health.indicator.type" = "liveness",
        "apollo.health.indicator.state.from" = "healthy",
        "apollo.health.indicator.state.to" = "unhealthy",
    );
}

#[test]
fn liveness_unhealthy_transition_sets_unhealthy_counter() {
    let ctx = TelemetryContext::new();
    let (signal, indicator) = LivenessSignal::pair("process");

    signal.set_unhealthy("deadlock detected");
    indicator.status();

    assert_metric!(
        ctx,
        "apollo.health.indicator.states",
        value: 1_i64,
        "apollo.health.indicator.name" = "process",
        "apollo.health.indicator.type" = "liveness",
        "apollo.health.indicator.state" = "unhealthy",
    );
}

#[test]
fn liveness_unhealthy_counter_cleared_on_recovery() {
    let ctx = TelemetryContext::new();
    let (signal, indicator) = LivenessSignal::pair("process");

    signal.set_unhealthy("oom");
    indicator.status();
    signal.set_healthy();
    indicator.status();

    assert_metric!(
        ctx,
        "apollo.health.indicator.states",
        value: 0_i64,
        "apollo.health.indicator.name" = "process",
        "apollo.health.indicator.type" = "liveness",
        "apollo.health.indicator.state" = "unhealthy",
    );
}

#[test]
fn liveness_warn_log_on_unhealthy() {
    let ctx = TelemetryContext::new();
    let (signal, indicator) = LivenessSignal::pair("process");

    signal.set_unhealthy("deadlock detected");
    indicator.status();

    assert_log!(
        ctx,
        "indicator unhealthy",
        level = log::Level::Warn,
        "apollo.health.indicator.name" = "process",
        "apollo.health.indicator.type" = "liveness",
        "apollo.health.indicator.reason" = "deadlock detected",
    );
}

#[test]
fn liveness_repeated_unhealthy_status_deduplicates_transition_telemetry() {
    let ctx = TelemetryContext::new();
    let (signal, indicator) = LivenessSignal::pair("process");

    signal.set_unhealthy("deadlock detected");
    indicator.status();
    indicator.status();

    assert_metric!(
        ctx,
        "apollo.health.indicator.transitions",
        value: 1,
        "apollo.health.indicator.name" = "process",
        "apollo.health.indicator.type" = "liveness",
        "apollo.health.indicator.state.from" = "healthy",
        "apollo.health.indicator.state.to" = "unhealthy",
    );
    assert_eq!(
        count_logs(&ctx, "indicator unhealthy", "process", "liveness"),
        1
    );
}

#[test]
fn cloned_liveness_indicator_observes_unhealthy_transition_once() {
    let ctx = TelemetryContext::new();
    let (signal, indicator) = LivenessSignal::pair("process");
    let clone = indicator.clone();

    signal.set_unhealthy("deadlock detected");
    indicator.status();
    clone.status();

    assert_metric!(
        ctx,
        "apollo.health.indicator.transitions",
        value: 1,
        "apollo.health.indicator.name" = "process",
        "apollo.health.indicator.type" = "liveness",
        "apollo.health.indicator.state.from" = "healthy",
        "apollo.health.indicator.state.to" = "unhealthy",
    );
    assert_eq!(
        count_logs(&ctx, "indicator unhealthy", "process", "liveness"),
        1
    );
}

#[test]
fn liveness_explicit_recovery_increments_transitions_counter() {
    let ctx = TelemetryContext::new();
    let (signal, indicator) = LivenessSignal::pair("process");

    signal.set_unhealthy("oom");
    indicator.status();
    signal.set_healthy();
    indicator.status();

    assert_metric!(
        ctx,
        "apollo.health.indicator.transitions",
        "apollo.health.indicator.name" = "process",
        "apollo.health.indicator.type" = "liveness",
        "apollo.health.indicator.state.from" = "unhealthy",
        "apollo.health.indicator.state.to" = "healthy",
    );
}

#[test]
fn liveness_info_log_on_recovery() {
    let ctx = TelemetryContext::new();
    let (signal, indicator) = LivenessSignal::pair("process");

    signal.set_unhealthy("oom");
    indicator.status();
    signal.set_healthy();
    indicator.status();

    assert_log!(
        ctx,
        "indicator recovered",
        level = log::Level::Info,
        "apollo.health.indicator.name" = "process",
        "apollo.health.indicator.type" = "liveness",
        "apollo.health.indicator.recovery_method" = "explicit",
    );
}

// --- Startup indicator ---

#[test]
fn startup_pending_counter_set_on_pair() {
    let ctx = TelemetryContext::new();
    let (_latch, _indicator) = StartupLatch::pair("init");

    assert_metric!(
        ctx,
        "apollo.health.indicator.states",
        value: 1_i64,
        "apollo.health.indicator.name" = "init",
        "apollo.health.indicator.type" = "startup",
        "apollo.health.indicator.state" = "pending",
    );
}

#[test]
fn startup_pending_counter_cleared_on_latch_fire() {
    let ctx = TelemetryContext::new();
    let (latch, indicator) = StartupLatch::pair("init");

    latch.mark_started();
    indicator.status();

    assert_metric!(
        ctx,
        "apollo.health.indicator.states",
        value: 0_i64,
        "apollo.health.indicator.name" = "init",
        "apollo.health.indicator.type" = "startup",
        "apollo.health.indicator.state" = "pending",
    );
}

#[test]
fn startup_latch_fire_increments_transitions_counter() {
    let ctx = TelemetryContext::new();
    let (latch, indicator) = StartupLatch::pair("init");

    latch.mark_started();
    indicator.status();

    assert_metric!(
        ctx,
        "apollo.health.indicator.transitions",
        "apollo.health.indicator.name" = "init",
        "apollo.health.indicator.type" = "startup",
        "apollo.health.indicator.state.from" = "pending",
        "apollo.health.indicator.state.to" = "started",
    );
}

#[test]
fn startup_info_log_on_latch_fire() {
    let ctx = TelemetryContext::new();
    let (latch, indicator) = StartupLatch::pair("init");

    latch.mark_started();
    indicator.status();

    assert_log!(
        ctx,
        "startup latch fired",
        level = log::Level::Info,
        "apollo.health.indicator.name" = "init",
        "apollo.health.indicator.type" = "startup",
        "apollo.health.indicator.recovery_method" = "explicit",
    );
}

#[test]
fn startup_repeated_started_status_deduplicates_completion_telemetry() {
    let ctx = TelemetryContext::new();
    let (latch, indicator) = StartupLatch::pair("init");

    latch.mark_started();
    indicator.status();
    indicator.status();

    assert_metric!(
        ctx,
        "apollo.health.indicator.transitions",
        value: 1,
        "apollo.health.indicator.name" = "init",
        "apollo.health.indicator.type" = "startup",
        "apollo.health.indicator.state.from" = "pending",
        "apollo.health.indicator.state.to" = "started",
    );
    assert_metric!(
        ctx,
        "apollo.health.indicator.states",
        value: 0_i64,
        "apollo.health.indicator.name" = "init",
        "apollo.health.indicator.type" = "startup",
        "apollo.health.indicator.state" = "pending",
    );
    assert_eq!(
        count_logs(&ctx, "startup latch fired", "init", "startup"),
        1
    );
}

#[test]
fn cloned_startup_indicator_observes_latch_fire_once() {
    let ctx = TelemetryContext::new();
    let (latch, indicator) = StartupLatch::pair("init");
    let clone = indicator.clone();

    latch.mark_started();
    indicator.status();
    clone.status();

    assert_metric!(
        ctx,
        "apollo.health.indicator.transitions",
        value: 1,
        "apollo.health.indicator.name" = "init",
        "apollo.health.indicator.type" = "startup",
        "apollo.health.indicator.state.from" = "pending",
        "apollo.health.indicator.state.to" = "started",
    );
    assert_metric!(
        ctx,
        "apollo.health.indicator.states",
        value: 0_i64,
        "apollo.health.indicator.name" = "init",
        "apollo.health.indicator.type" = "startup",
        "apollo.health.indicator.state" = "pending",
    );
    assert_eq!(
        count_logs(&ctx, "startup latch fired", "init", "startup"),
        1
    );
}

// --- Probe request counter ---

#[tokio::test]
async fn probe_counter_liveness_ok() {
    let ctx = TelemetryContext::new();
    let mut svc = HealthEndpoints::builder(default_config())
        .build()
        .into_service();
    let _ = svc
        .call(Request::builder().uri("/health/live").body(()).unwrap())
        .await
        .unwrap();

    assert_metric!(
        ctx,
        "apollo.health.probe.requests",
        "apollo.health.probe.type" = "liveness",
        "http.response.status_code" = 200i64,
    );
}

#[tokio::test]
async fn probe_counter_readiness_unavailable() {
    let ctx = TelemetryContext::new();
    let (signal, indicator) = ReadinessSignal::pair("backpressure");
    signal.report_unhealthy("overloaded");
    let mut svc = HealthEndpoints::builder(default_config())
        .readiness(indicator)
        .build()
        .into_service();
    let _ = svc
        .call(Request::builder().uri("/health/ready").body(()).unwrap())
        .await
        .unwrap();

    assert_metric!(
        ctx,
        "apollo.health.probe.requests",
        "apollo.health.probe.type" = "readiness",
        "http.response.status_code" = 503i64,
    );
}

#[tokio::test]
async fn probe_counter_startup_pending() {
    let ctx = TelemetryContext::new();
    let (_latch, indicator) = StartupLatch::pair("init");
    let mut svc = HealthEndpoints::builder(default_config())
        .startup(indicator)
        .build()
        .into_service();
    let _ = svc
        .call(Request::builder().uri("/health/startup").body(()).unwrap())
        .await
        .unwrap();

    assert_metric!(
        ctx,
        "apollo.health.probe.requests",
        "apollo.health.probe.type" = "startup",
        "http.response.status_code" = 503i64,
    );
}
