//! Tests for log isolation.

use apollo_opentelemetry_test::{TelemetryContext, assert_log};
use log::{debug, error, info, warn};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn test_sync_log_capture() {
    let ctx = TelemetryContext::new();

    info!("info message");
    warn!("warning message");
    error!("error message");
    debug!("debug message");

    assert_log!(ctx, "info message");
    assert_log!(ctx, "warning message");
    assert_log!(ctx, "error message");
    assert_log!(ctx, "debug message");

    // With level assertions
    assert_log!(ctx, "info message", level = log::Level::Info);
    assert_log!(ctx, "warning message", level = log::Level::Warn);
    assert_log!(ctx, "error message", level = log::Level::Error);
    assert_log!(ctx, "debug message", level = log::Level::Debug);
}

#[tokio::test]
async fn test_async_log_capture() {
    let ctx = TelemetryContext::new();

    info!("async log 1");
    info!("async log 2");

    assert_log!(ctx, "async log 1");
    assert_log!(ctx, "async log 2");
}

#[test]
fn test_concurrent_log_isolation() {
    use std::thread;

    let success_count = Arc::new(AtomicUsize::new(0));
    let handles: Vec<_> = (0..10)
        .map(|i| {
            let success_count = Arc::clone(&success_count);
            thread::spawn(move || {
                let ctx = TelemetryContext::new();

                info!("thread {} log", i);

                let logs = ctx.logs();
                if logs.len() == 1 && logs[0].message == format!("thread {} log", i) {
                    success_count.fetch_add(1, Ordering::SeqCst);
                }
            })
        })
        .collect();

    for handle in handles {
        handle.join().expect("thread panicked");
    }

    assert_eq!(success_count.load(Ordering::SeqCst), 10);
}

#[test]
fn test_logs_at_level() {
    let ctx = TelemetryContext::new();

    info!("info 1");
    warn!("warn 1");
    info!("info 2");
    error!("error 1");

    let info_logs = ctx.logs_at_level(log::Level::Info);
    assert_eq!(info_logs.len(), 2);

    let warn_logs = ctx.logs_at_level(log::Level::Warn);
    assert_eq!(warn_logs.len(), 1);
}

#[test]
fn test_log_with_attributes() {
    let ctx = TelemetryContext::new();

    info!(user_id = 123, action = "login"; "user logged in");
    info!(method = "GET", path = "/api/users"; "http request");

    assert_log!(ctx, "user logged in");
    assert_log!(ctx, "user logged in", "user_id" => "123");
    assert_log!(ctx, "user logged in", "action" => "login");
    assert_log!(ctx, "user logged in", "user_id" => "123", "action" => "login");
    assert_log!(ctx, "user logged in", level = log::Level::Info, "user_id" => "123");

    assert_log!(ctx, "http request", "method" => "GET", "path" => "/api/users");
}
