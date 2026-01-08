//! Integration tests for the `#[traced]` proc macro.

use apollo_opentelemetry::traced;
use opentelemetry::trace::SpanKind;

// ============ Basic sync function tests ============

#[traced]
fn simple_function() -> i32 {
    42
}

#[traced(name = "custom-name")]
fn named_function() {}

#[traced(kind = SpanKind::Internal)]
fn function_with_kind() {}

#[traced(name = "full-traced", kind = SpanKind::Server)]
fn full_function() {}

// ============ Basic async function tests ============

#[traced]
async fn async_simple() -> i32 {
    42
}

#[traced(name = "async-custom")]
async fn async_named() {}

#[traced(kind = SpanKind::Client)]
async fn async_with_kind() {}

#[traced(name = "async-full", kind = SpanKind::Client)]
async fn async_full() {}

// ============ Parameter attribute tests ============

#[traced]
fn param_attr_simple(#[attr] user_id: i64) {
    let _ = user_id;
}

#[traced]
fn param_attr_custom_key(#[attr("http.method")] method: &str) {
    let _ = method;
}

#[traced]
fn param_attr_multiple(#[attr] id: i64, #[attr("request.path")] path: &str, other: bool) {
    let _ = (id, path, other);
}

#[traced(name = "combined", kind = SpanKind::Server)]
fn param_attr_with_options(#[attr] request_id: &str) {
    let _ = request_id;
}

#[traced]
async fn async_param_attr(#[attr("user.id")] user_id: i64) {
    let _ = user_id;
}

#[traced(name = "http.request", kind = SpanKind::Client)]
async fn async_full_with_attrs(#[attr("http.url")] url: &str) {
    let _ = url;
}

// ============ Tests ============

#[test]
fn test_traced_sync_functions() {
    assert_eq!(simple_function(), 42);
    named_function();
    function_with_kind();
    full_function();
}

#[test]
fn test_traced_param_attrs() {
    param_attr_simple(123);
    param_attr_custom_key("POST");
    param_attr_multiple(456, "/api/users", true);
    param_attr_with_options("req-123");
}

#[tokio::test]
async fn test_traced_async_functions() {
    assert_eq!(async_simple().await, 42);
    async_named().await;
    async_with_kind().await;
    async_full().await;
    async_param_attr(789).await;
    async_full_with_attrs("https://example.com").await;
}
