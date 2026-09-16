//! Tests for log capture and assertion macros.

use apollo_opentelemetry_test::{
    TelemetryContext, assert_log, assert_log_contains, assert_logs_snapshot,
};
use log::info;

// --- Basic capture tests ---

#[test]
fn test_capture_no_async_runtime() {
    let ctx = TelemetryContext::new();
    info!("test message");
    assert_eq!(ctx.logs().len(), 1);
}

#[tokio::test]
async fn test_capture_tokio_runtime() {
    let ctx = TelemetryContext::new();
    info!("test message");
    assert_eq!(ctx.logs().len(), 1);
}

#[tokio::test]
async fn test_logs_call_is_side_effect_free() {
    let ctx = TelemetryContext::new();
    info!("test message");

    // We had an issue where calling `ctx.metrics()` caused a clone of each metric to be added.
    // This test just proves that it was a metrics-specific problem!
    assert_eq!(ctx.logs().len(), 1);
    assert_eq!(ctx.logs().len(), 1);
    assert_eq!(ctx.logs().len(), 1);
}

// --- assert_log! tests ---

#[test]
fn test_assert_log_by_message() {
    let ctx = TelemetryContext::new();
    info!("my message");
    assert_log!(ctx, "my message");
}

#[test]
fn test_assert_log_by_level() {
    use log::{debug, error, warn};

    let ctx = TelemetryContext::new();
    info!("info message");
    warn!("warn message");
    error!("error message");
    debug!("debug message");

    assert_log!(ctx, "info message", level = log::Level::Info);
    assert_log!(ctx, "warn message", level = log::Level::Warn);
    assert_log!(ctx, "error message", level = log::Level::Error);
    assert_log!(ctx, "debug message", level = log::Level::Debug);
}

#[test]
fn test_assert_log_by_attributes() {
    let ctx = TelemetryContext::new();
    info!(user_id = 123; "user action");
    assert_log!(ctx, "user action", "user_id" = 123i64);
}

#[test]
fn test_assert_log_attribute_absent() {
    let ctx = TelemetryContext::new();
    info!(user_id = 123; "user action");
    assert_log!(ctx, "user action", "user_id" = 123i64, !"session_id");
}

#[test]
#[should_panic(expected = "session_id: expected absent, got Int(42)")]
fn test_assert_log_attribute_absent_fails_when_present() {
    let ctx = TelemetryContext::new();
    info!(session_id = 42; "user action");
    assert_log!(ctx, "user action", !"session_id");
}

#[test]
fn test_assert_log_by_level_and_attributes() {
    let ctx = TelemetryContext::new();
    info!(method = "GET", path = "/api"; "http request");
    assert_log!(
        ctx,
        "http request",
        level = log::Level::Info,
        "method" = "GET"
    );
}

// --- assert_log_contains! tests ---

#[test]
fn test_assert_log_contains_by_message() {
    let ctx = TelemetryContext::new();
    info!("hello world");
    assert_log_contains!(ctx, "hello");
    assert_log_contains!(ctx, "world");
}

#[test]
fn test_assert_log_contains_by_level() {
    use log::warn;

    let ctx = TelemetryContext::new();
    info!("info message here");
    warn!("warning message here");

    assert_log_contains!(ctx, "info", level = log::Level::Info);
    assert_log_contains!(ctx, "warning", level = log::Level::Warn);
}

#[test]
fn test_assert_log_contains_by_attributes() {
    let ctx = TelemetryContext::new();
    info!(user_id = 456; "user performed action");
    assert_log_contains!(ctx, "performed", "user_id" = 456i64);
}

#[test]
fn test_assert_log_contains_by_level_and_attributes() {
    let ctx = TelemetryContext::new();
    info!(method = "POST", path = "/api/users"; "http request received");
    assert_log_contains!(
        ctx,
        "request",
        level = log::Level::Info,
        "method" = "POST",
        "path" = "/api/users",
    );
}

// --- Type mismatch error message tests ---

#[test]
#[should_panic(expected = "expected String with value \"123\", got Int(123)")]
fn test_log_type_mismatch_string_vs_int() {
    let ctx = TelemetryContext::new();
    info!(count = 123; "event");
    // This should fail with a helpful error showing type mismatch
    assert_log!(ctx, "event", "count" = "123");
}

#[test]
#[should_panic(expected = "expected I64 with value 123, got String(\"123\")")]
fn test_log_type_mismatch_int_vs_string() {
    let ctx = TelemetryContext::new();
    info!(count = "123"; "event");
    // This should fail with a helpful error showing type mismatch
    assert_log!(ctx, "event", "count" = 123i64);
}

#[test]
#[should_panic(expected = "expected Bool with value true, got String(\"true\")")]
fn test_log_type_mismatch_bool_vs_string() {
    let ctx = TelemetryContext::new();
    info!(enabled = "true"; "event");
    assert_log!(ctx, "event", "enabled" = true);
}

// --- Snapshot tests ---

#[test]
fn test_snapshot() {
    let ctx = TelemetryContext::new();
    info!("snapshot message");
    assert_logs_snapshot!(ctx);
}

#[test]
fn test_snapshot_inline() {
    let ctx = TelemetryContext::new();
    info!("inline message");
    assert_logs_snapshot!(ctx, @r#"
    - level: Info
      message: inline message
      target: logs
    "#);
}

// --- Isolation tests ---

#[test]
fn test_isolation_sync() {
    use std::thread;

    let handles: Vec<_> = (0..10)
        .map(|_| {
            thread::spawn(|| {
                let ctx = TelemetryContext::new();
                info!("isolated message");
                assert_eq!(ctx.logs().len(), 1);
            })
        })
        .collect();

    for handle in handles {
        handle.join().expect("thread panicked");
    }
}

#[test]
fn test_isolation_cleanup_on_drop() {
    {
        let ctx = TelemetryContext::new();
        info!("before drop");
        assert_eq!(ctx.logs().len(), 1);
    }

    let ctx = TelemetryContext::new();
    info!("after drop");
    assert_eq!(ctx.logs().len(), 1);
    assert_log!(ctx, "after drop");
}

#[tokio::test]
async fn test_spawned_tasks_share_context() {
    let ctx = TelemetryContext::new();

    tokio::spawn(async {
        info!("spawned-log");
    })
    .await
    .unwrap();

    assert_eq!(ctx.logs().len(), 1);
    assert_log!(ctx, "spawned-log");
}

#[test]
fn log_from_within_block_on() {
    // This test reproduces the issue where libraries like wiremock use `block_on()`.
    let ctx = TelemetryContext::new();

    futures::executor::block_on(async {
        log::info!("logging from within block_on");
    });

    assert_eq!(ctx.logs().len(), 1);
}
