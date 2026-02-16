//! Tests for the `#[traced]` attribute macro.

use apollo_opentelemetry::traced;
use apollo_opentelemetry_test::{TelemetryContext, assert_spans_snapshot};
use opentelemetry::trace::SpanKind;

// ============ Basic sync function tests ============

#[test]
fn test_traced_sync_default_name() {
    #[traced]
    fn my_function() {}

    let ctx = TelemetryContext::new();
    my_function();
    assert_spans_snapshot!(ctx, @r#"
    - name: my_function
      span_kind: Internal
      is_sampled: true
    "#);
}

#[test]
fn test_traced_sync_custom_name() {
    #[traced("custom-span")]
    fn handler() {}

    let ctx = TelemetryContext::new();
    handler();
    assert_spans_snapshot!(ctx, @r#"
    - name: custom-span
      span_kind: Internal
      is_sampled: true
    "#);
}

#[test]
fn test_traced_sync_with_kind() {
    #[traced("handle-request", kind: SpanKind::Server)]
    fn handle_request() {}

    let ctx = TelemetryContext::new();
    handle_request();
    assert_spans_snapshot!(ctx, @r#"
    - name: handle-request
      span_kind: Server
      is_sampled: true
    "#);
}

#[test]
fn test_traced_sync_with_attributes() {
    #[traced("db-query", "db.system" = "postgresql")]
    fn query_database() {}

    let ctx = TelemetryContext::new();
    query_database();
    assert_spans_snapshot!(ctx, @r#"
    - name: db-query
      span_kind: Internal
      is_sampled: true
      attributes:
        db.system: postgresql
    "#);
}

#[test]
fn test_traced_sync_with_kind_and_attributes() {
    #[traced("http-request", kind: SpanKind::Client, "http.method" = "GET")]
    fn make_request() {}

    let ctx = TelemetryContext::new();
    make_request();
    assert_spans_snapshot!(ctx, @r#"
    - name: http-request
      span_kind: Client
      is_sampled: true
      attributes:
        http.method: GET
    "#);
}

#[test]
fn test_traced_sync_with_explicit_tracer() {
    #[traced("my-component", "process")]
    fn process_data() {}

    let ctx = TelemetryContext::new();
    process_data();
    assert_spans_snapshot!(ctx, @r#"
    - name: process
      span_kind: Internal
      is_sampled: true
    "#);
}

#[test]
fn test_traced_sync_returns_value() {
    #[traced("compute")]
    fn compute() -> i32 {
        42
    }

    let ctx = TelemetryContext::new();
    let result = compute();
    assert_eq!(result, 42);
    assert_spans_snapshot!(ctx, @r#"
    - name: compute
      span_kind: Internal
      is_sampled: true
    "#);
}

// ============ Basic async function tests ============

#[tokio::test]
async fn test_traced_async_default_name() {
    #[traced]
    async fn my_async_function() {}

    let ctx = TelemetryContext::new();
    my_async_function().await;
    assert_spans_snapshot!(ctx, @r#"
    - name: my_async_function
      span_kind: Internal
      is_sampled: true
    "#);
}

#[tokio::test]
async fn test_traced_async_custom_name() {
    #[traced("async-handler")]
    async fn handler() {}

    let ctx = TelemetryContext::new();
    handler().await;
    assert_spans_snapshot!(ctx, @r#"
    - name: async-handler
      span_kind: Internal
      is_sampled: true
    "#);
}

#[tokio::test]
async fn test_traced_async_with_kind() {
    #[traced("handle-request", kind: SpanKind::Server)]
    async fn handle_request() {}

    let ctx = TelemetryContext::new();
    handle_request().await;
    assert_spans_snapshot!(ctx, @r#"
    - name: handle-request
      span_kind: Server
      is_sampled: true
    "#);
}

#[tokio::test]
async fn test_traced_async_with_attributes() {
    #[traced("fetch-data", "service" = "api")]
    async fn fetch_data() {}

    let ctx = TelemetryContext::new();
    fetch_data().await;
    assert_spans_snapshot!(ctx, @r#"
    - name: fetch-data
      span_kind: Internal
      is_sampled: true
      attributes:
        service: api
    "#);
}

#[tokio::test]
async fn test_traced_async_returns_value() {
    #[traced("async-compute")]
    async fn compute() -> i32 {
        42
    }

    let ctx = TelemetryContext::new();
    let result = compute().await;
    assert_eq!(result, 42);
    assert_spans_snapshot!(ctx, @r#"
    - name: async-compute
      span_kind: Internal
      is_sampled: true
    "#);
}

// ============ Parameter attribute tests ============

#[test]
fn test_traced_param_attribute() {
    #[traced]
    fn process(#[attr] user_id: i64) {
        let _ = user_id;
    }

    let ctx = TelemetryContext::new();
    process(123);
    assert_spans_snapshot!(ctx, @r#"
    - name: process
      span_kind: Internal
      is_sampled: true
      attributes:
        user_id: "123"
    "#);
}

#[test]
fn test_traced_param_attribute_custom_key() {
    #[traced]
    fn process(#[attr("request.user_id")] user_id: i64) {
        let _ = user_id;
    }

    let ctx = TelemetryContext::new();
    process(456);
    assert_spans_snapshot!(ctx, @r#"
    - name: process
      span_kind: Internal
      is_sampled: true
      attributes:
        request.user_id: "456"
    "#);
}

#[test]
fn test_traced_multiple_param_attributes() {
    #[traced("http-handler")]
    fn handle(#[attr] method: &str, #[attr("http.path")] path: &str) {
        let _ = (method, path);
    }

    let ctx = TelemetryContext::new();
    handle("GET", "/api/users");
    assert_spans_snapshot!(ctx, @r#"
    - name: http-handler
      span_kind: Internal
      is_sampled: true
      attributes:
        http.path: /api/users
        method: GET
    "#);
}

#[test]
fn test_traced_mixed_manual_and_param_attributes() {
    #[traced("request", "service" = "api")]
    fn handle(#[attr] user_id: i64) {
        let _ = user_id;
    }

    let ctx = TelemetryContext::new();
    handle(789);
    assert_spans_snapshot!(ctx, @r#"
    - name: request
      span_kind: Internal
      is_sampled: true
      attributes:
        service: api
        user_id: "789"
    "#);
}

// ============ Nested span tests ============

#[test]
fn test_traced_nested_sync() {
    #[traced("outer")]
    fn outer() {
        inner();
    }

    #[traced("inner")]
    fn inner() {}

    let ctx = TelemetryContext::new();
    outer();
    assert_spans_snapshot!(ctx, @r#"
    - name: inner
      span_kind: Internal
      has_parent: true
      is_sampled: true
    - name: outer
      span_kind: Internal
      is_sampled: true
    "#);
}

#[tokio::test]
async fn test_traced_nested_async() {
    #[traced("async-outer")]
    async fn outer() {
        inner().await;
    }

    #[traced("async-inner")]
    async fn inner() {}

    let ctx = TelemetryContext::new();
    outer().await;
    assert_spans_snapshot!(ctx, @r#"
    - name: async-inner
      span_kind: Internal
      has_parent: true
      is_sampled: true
    - name: async-outer
      span_kind: Internal
      is_sampled: true
    "#);
}

// ============ Full example test ============

#[tokio::test]
async fn test_traced_full_example() {
    #[traced("http-client", "http.request", kind: SpanKind::Client, "http.method" = "GET")]
    async fn make_request(#[attr("http.url")] url: &str) -> i32 {
        let _ = url;
        200
    }

    let ctx = TelemetryContext::new();
    let status = make_request("https://example.com").await;
    assert_eq!(status, 200);
    assert_spans_snapshot!(ctx, @r#"
    - name: http.request
      span_kind: Client
      is_sampled: true
      attributes:
        http.method: GET
        http.url: "https://example.com"
    "#);
}

// ============ Automatic span status tests ============

#[test]
fn test_traced_sync_result_ok_sets_status() {
    #[traced("process")]
    fn process() -> Result<i32, &'static str> {
        Ok(42)
    }

    let ctx = TelemetryContext::new();
    let result = process();
    assert_eq!(result, Ok(42));
    assert_spans_snapshot!(ctx, @r#"
    - name: process
      span_kind: Internal
      is_sampled: true
      status: Ok
    "#);
}

#[test]
fn test_traced_sync_result_err_sets_status() {
    #[traced("process")]
    fn process() -> Result<i32, &'static str> {
        Err("something failed")
    }

    let ctx = TelemetryContext::new();
    let result = process();
    assert_eq!(result, Err("something failed"));
    assert_spans_snapshot!(ctx, @r#"
    - name: process
      span_kind: Internal
      is_sampled: true
      status: "Error { description: \"something failed\" }"
    "#);
}

#[test]
fn test_traced_sync_question_mark_sets_error_status() {
    fn fallible() -> Result<(), &'static str> {
        Err("inner error")
    }

    #[traced("outer")]
    fn outer() -> Result<(), &'static str> {
        fallible()?;
        Ok(())
    }

    let ctx = TelemetryContext::new();
    let result = outer();
    assert_eq!(result, Err("inner error"));
    assert_spans_snapshot!(ctx, @r#"
    - name: outer
      span_kind: Internal
      is_sampled: true
      status: "Error { description: \"inner error\" }"
    "#);
}

#[tokio::test]
async fn test_traced_async_result_ok_sets_status() {
    #[traced("async-process")]
    async fn process() -> Result<i32, &'static str> {
        Ok(42)
    }

    let ctx = TelemetryContext::new();
    let result = process().await;
    assert_eq!(result, Ok(42));
    assert_spans_snapshot!(ctx, @r#"
    - name: async-process
      span_kind: Internal
      is_sampled: true
      status: Ok
    "#);
}

#[tokio::test]
async fn test_traced_async_result_err_sets_status() {
    #[traced("async-process")]
    async fn process() -> Result<i32, &'static str> {
        Err("async failure")
    }

    let ctx = TelemetryContext::new();
    let result = process().await;
    assert_eq!(result, Err("async failure"));
    assert_spans_snapshot!(ctx, @r#"
    - name: async-process
      span_kind: Internal
      is_sampled: true
      status: "Error { description: \"async failure\" }"
    "#);
}

#[tokio::test]
async fn test_traced_async_question_mark_sets_error_status() {
    async fn fallible() -> Result<(), &'static str> {
        Err("async inner error")
    }

    #[traced("async-outer")]
    async fn outer() -> Result<(), &'static str> {
        fallible().await?;
        Ok(())
    }

    let ctx = TelemetryContext::new();
    let result = outer().await;
    assert_eq!(result, Err("async inner error"));
    assert_spans_snapshot!(ctx, @r#"
    - name: async-outer
      span_kind: Internal
      is_sampled: true
      status: "Error { description: \"async inner error\" }"
    "#);
}

#[test]
fn test_traced_sync_non_result_no_status() {
    #[traced("compute")]
    fn compute() -> i32 {
        42
    }

    let ctx = TelemetryContext::new();
    let result = compute();
    assert_eq!(result, 42);
    // Non-Result return types should not set span status
    assert_spans_snapshot!(ctx, @r#"
    - name: compute
      span_kind: Internal
      is_sampled: true
    "#);
}
