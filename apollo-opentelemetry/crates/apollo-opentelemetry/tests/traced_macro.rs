//! Integration tests for the `#[traced]` proc macro.

use apollo_opentelemetry::traced;
use apollo_opentelemetry_test::{TelemetryContext, assert_spans_snapshot};
use opentelemetry::trace::SpanKind;

// ============ Basic usage ============

#[traced]
fn simple_function() -> i32 {
    42
}

#[test]
fn test_traced_simple_function() {
    let ctx = TelemetryContext::new();
    let result = simple_function();
    assert_eq!(result, 42);
    assert_spans_snapshot!(ctx, @r#"
    - name: simple_function
      span_kind: Internal
      is_sampled: true
    "#);
}

// ============ Custom span name ============

#[traced("custom-span-name")]
fn function_with_custom_name() {}

#[test]
fn test_traced_custom_name() {
    let ctx = TelemetryContext::new();
    function_with_custom_name();
    assert_spans_snapshot!(ctx, @r#"
    - name: custom-span-name
      span_kind: Internal
      is_sampled: true
    "#);
}

// ============ Span kind ============

#[traced(kind: SpanKind::Server)]
fn server_handler() {}

#[test]
fn test_traced_with_kind_only() {
    let ctx = TelemetryContext::new();
    server_handler();
    assert_spans_snapshot!(ctx, @r#"
    - name: server_handler
      span_kind: Server
      is_sampled: true
    "#);
}

#[traced("custom-handler", kind: SpanKind::Server)]
fn custom_server_handler() {}

#[test]
fn test_traced_with_name_and_kind() {
    let ctx = TelemetryContext::new();
    custom_server_handler();
    assert_spans_snapshot!(ctx, @r#"
    - name: custom-handler
      span_kind: Server
      is_sampled: true
    "#);
}

// ============ Name and kind combined ============

#[traced("http.request", kind: SpanKind::Client)]
fn make_request() {}

#[test]
fn test_traced_name_and_kind() {
    let ctx = TelemetryContext::new();
    make_request();
    assert_spans_snapshot!(ctx, @r#"
    - name: http.request
      span_kind: Client
      is_sampled: true
    "#);
}

// ============ Manual attributes ============

#[traced("db-query", "db.system" = "postgresql")]
fn query_database() {}

// Using a parameter as an attribute value in the macro args
#[traced("http.request", "http.method" = method)]
fn request_with_param_in_attr(method: &'static str) -> &'static str {
    method
}

// Using http::Method directly - IntoValue handles the conversion
// The macro automatically takes a reference to avoid moving the value
#[traced("http.request", "http.method" = method)]
fn request_with_http_method(method: http::Method) -> http::Method {
    method
}

#[test]
fn test_traced_with_manual_attrs() {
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
fn test_traced_with_param_in_manual_attr() {
    let ctx = TelemetryContext::new();
    let result = request_with_param_in_attr("GET");
    assert_eq!(result, "GET");
    assert_spans_snapshot!(ctx, @r#"
    - name: http.request
      span_kind: Internal
      is_sampled: true
      attributes:
        http.method: GET
    "#);
}

#[test]
fn test_traced_with_http_method() {
    let ctx = TelemetryContext::new();
    let result = request_with_http_method(http::Method::GET);
    assert_eq!(result, http::Method::GET);
    assert_spans_snapshot!(ctx, @r#"
    - name: http.request
      span_kind: Internal
      is_sampled: true
      attributes:
        http.method: GET
    "#);
}

#[traced("http.request", kind: SpanKind::Client, "http.method" = "GET", "http.scheme" = "https")]
fn request_with_attrs() {}

#[test]
fn test_traced_with_kind_and_manual_attrs() {
    let ctx = TelemetryContext::new();
    request_with_attrs();
    assert_spans_snapshot!(ctx, @r#"
    - name: http.request
      span_kind: Client
      is_sampled: true
      attributes:
        http.method: GET
        http.scheme: https
    "#);
}

// ============ Custom tracer name ============

#[traced("my-component", "process")]
fn function_with_tracer() {}

#[test]
fn test_traced_with_tracer() {
    let ctx = TelemetryContext::new();
    function_with_tracer();
    assert_spans_snapshot!(ctx, @r#"
    - name: process
      span_kind: Internal
      is_sampled: true
    "#);
}

#[traced("http-client", "http.request", kind: SpanKind::Client, "http.method" = "GET")]
fn full_traced_function(#[attr] status: i64) {
    let _ = status;
}

#[test]
fn test_traced_full_options() {
    let ctx = TelemetryContext::new();
    full_traced_function(200);
    assert_spans_snapshot!(ctx, @r#"
    - name: http.request
      span_kind: Client
      is_sampled: true
      attributes:
        http.method: GET
        status: "200"
    "#);
}

// ============ Async functions ============

#[traced]
async fn async_function() -> i32 {
    tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    42
}

#[tokio::test]
async fn test_traced_async_function() {
    let ctx = TelemetryContext::new();
    let result = async_function().await;
    assert_eq!(result, 42);
    assert_spans_snapshot!(ctx, @r#"
    - name: async_function
      span_kind: Internal
      is_sampled: true
    "#);
}

#[traced("async-with-kind", kind: SpanKind::Server)]
async fn async_with_options() {}

#[tokio::test]
async fn test_traced_async_with_options() {
    let ctx = TelemetryContext::new();
    async_with_options().await;
    assert_spans_snapshot!(ctx, @r#"
    - name: async-with-kind
      span_kind: Server
      is_sampled: true
    "#);
}

// ============ Parameter attributes ============

#[traced]
fn with_param_attr(#[attr] user_id: i64) -> i64 {
    user_id
}

#[test]
fn test_traced_with_param_attr() {
    let ctx = TelemetryContext::new();
    let result = with_param_attr(123);
    assert_eq!(result, 123);
    assert_spans_snapshot!(ctx, @r#"
    - name: with_param_attr
      span_kind: Internal
      is_sampled: true
      attributes:
        user_id: "123"
    "#);
}

// Note: String attributes require owned String values because KeyValue
// needs 'static lifetime. Use String instead of &str for string attributes.
#[traced]
fn with_custom_attr_key(#[attr("request.method")] method: String) -> String {
    method
}

#[test]
fn test_traced_with_custom_attr_key() {
    let ctx = TelemetryContext::new();
    let result = with_custom_attr_key("GET".to_string());
    assert_eq!(result, "GET");
    assert_spans_snapshot!(ctx, @r#"
    - name: with_custom_attr_key
      span_kind: Internal
      is_sampled: true
      attributes:
        request.method: GET
    "#);
}

#[traced("with_multiple_attrs", kind: SpanKind::Client)]
fn with_multiple_attrs(
    #[attr("http.status")] status: i64,
    #[attr] timeout: i64,
) {
    let _ = (status, timeout);
}

#[test]
fn test_traced_with_multiple_attrs() {
    let ctx = TelemetryContext::new();
    with_multiple_attrs(200, 30);
    assert_spans_snapshot!(ctx, @r#"
    - name: with_multiple_attrs
      span_kind: Client
      is_sampled: true
      attributes:
        http.status: "200"
        timeout: "30"
    "#);
}

// ============ Async with attributes ============

#[traced]
async fn async_with_attrs(#[attr] request_id: i64) {
    let _ = request_id;
    tokio::time::sleep(std::time::Duration::from_millis(1)).await;
}

#[tokio::test]
async fn test_traced_async_with_attrs() {
    let ctx = TelemetryContext::new();
    async_with_attrs(123).await;
    assert_spans_snapshot!(ctx, @r#"
    - name: async_with_attrs
      span_kind: Internal
      is_sampled: true
      attributes:
        request_id: "123"
    "#);
}

// ============ Nested spans ============

#[traced("outer")]
fn outer_function() {
    inner_function();
}

#[traced("inner")]
fn inner_function() {}

#[test]
fn test_traced_nested() {
    let ctx = TelemetryContext::new();
    outer_function();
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

#[traced("async-outer")]
async fn async_outer() {
    async_inner().await;
}

#[traced("async-inner")]
async fn async_inner() {
    tokio::time::sleep(std::time::Duration::from_millis(1)).await;
}

#[tokio::test]
async fn test_traced_async_nested() {
    let ctx = TelemetryContext::new();
    async_outer().await;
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

// ============ With other attributes ============

#[traced]
#[inline]
fn function_with_inline() -> i32 {
    42
}

#[test]
fn test_traced_preserves_other_attrs() {
    let ctx = TelemetryContext::new();
    let result = function_with_inline();
    assert_eq!(result, 42);
    assert_spans_snapshot!(ctx, @r#"
    - name: function_with_inline
      span_kind: Internal
      is_sampled: true
    "#);
}
