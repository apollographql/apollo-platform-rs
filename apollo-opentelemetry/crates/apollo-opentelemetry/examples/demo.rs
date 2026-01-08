//! Demo of apollo-opentelemetry instrumentation.
//!
//! This example demonstrates the three ways to instrument code with spans:
//!
//! 1. **`#[traced]` macro** - Automatic function instrumentation (recommended)
//! 2. **`span_guard!` macro** - Scoped spans with automatic cleanup
//! 3. **`span!` macro** - Manual span management
//!
//! Run with:
//! ```sh
//! cargo run -p apollo-opentelemetry --example demo
//! ```

use apollo_opentelemetry::{OpenTelemetryConfig, Telemetry, span, span_guard, traced};
use opentelemetry::trace::SpanKind;
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config: OpenTelemetryConfig =
        apollo_configuration::parse_yaml(include_str!("demo.yaml"), &Default::default())?;

    let _telemetry = Telemetry::builder(config)
        .with_global_tracer_provider()
        .build()?;

    println!("=== Apollo Telemetry Demo ===\n");

    // Demonstrate the #[traced] macro
    demo_traced_macro().await;

    // Demonstrate the span_guard! macro
    demo_span_guard_macro();

    // Demonstrate the span! macro
    demo_span_macro();

    println!("\n=== Demo Complete ===");
    Ok(())
}

// ============================================================================
// #[traced] macro demonstrations
// ============================================================================

/// The `#[traced]` macro automatically instruments functions with spans.
/// This is the recommended approach for most use cases.
async fn demo_traced_macro() {
    println!("1. #[traced] macro - Automatic function instrumentation\n");

    // Basic sync function
    let result = calculate_sum(10, 20);
    println!("   calculate_sum(10, 20) = {result}");

    // Async function
    let data = fetch_data("users").await;
    println!("   fetch_data(\"users\") = {data:?}");

    // With custom span name and kind
    handle_request("/api/health").await;

    // With parameter attributes
    process_order(12345, "express").await;

    println!();
}

/// Basic traced sync function - span name defaults to "calculate_sum".
#[traced]
fn calculate_sum(a: i32, b: i32) -> i32 {
    std::thread::sleep(Duration::from_millis(10));
    a + b
}

/// Traced async function - works seamlessly with async/await.
#[traced]
async fn fetch_data(resource: &str) -> Vec<String> {
    tokio::time::sleep(Duration::from_millis(20)).await;
    vec![format!("{resource}_1"), format!("{resource}_2")]
}

/// Custom span name and kind for server-side handlers.
#[traced(name = "http.request", kind = SpanKind::Server)]
async fn handle_request(path: &str) {
    println!("   Handling request to {path}");
    tokio::time::sleep(Duration::from_millis(15)).await;
}

/// Parameter attributes automatically become span attributes.
#[traced(name = "order.process", kind = SpanKind::Internal)]
async fn process_order(#[attr] order_id: u64, #[attr("shipping.method")] shipping: &str) {
    println!("   Processing order {order_id} with {shipping} shipping");
    tokio::time::sleep(Duration::from_millis(25)).await;
}

// ============================================================================
// span_guard! macro demonstrations
// ============================================================================

/// The `span_guard!` macro creates scoped spans that automatically end
/// when the guard is dropped. Ideal for synchronous code blocks.
fn demo_span_guard_macro() {
    println!("2. span_guard! macro - Scoped spans with automatic cleanup\n");

    validate_input("user@example.com");
    transform_data(&[1, 2, 3, 4, 5]);

    println!();
}

/// Simple scoped span - ends automatically when function returns.
fn validate_input(input: &str) {
    let _guard = span_guard!("validate_input");

    println!("   Validating: {input}");
    std::thread::sleep(Duration::from_millis(10));

    // Nested span with attributes
    {
        let _inner = span_guard!("check_format", "input.type" = "email");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Span with kind and multiple attributes.
fn transform_data(data: &[i32]) {
    let _guard = span_guard!(
        "transform_data",
        kind: SpanKind::Internal,
        "data.count" = data.len() as i64
    );

    let sum: i32 = data.iter().sum();
    println!("   Transformed {} items, sum = {sum}", data.len());
    std::thread::sleep(Duration::from_millis(15));
}

// ============================================================================
// span! macro demonstrations
// ============================================================================

/// The `span!` macro provides manual span control. Use this when you need
/// to pass spans around or manage their lifecycle explicitly.
fn demo_span_macro() {
    println!("3. span! macro - Manual span management\n");

    query_database("SELECT * FROM users");
    call_external_service("https://api.example.com");
}

/// Manual span - useful when you need the span object itself.
fn query_database(query: &str) {
    use opentelemetry::trace::Span;

    let mut span = span!(
        "db.query",
        kind: SpanKind::Client,
        "db.system" = "postgresql",
        "db.statement" = query.to_owned()
    );

    println!("   Executing: {query}");
    std::thread::sleep(Duration::from_millis(20));

    // Can add events or update attributes during execution
    span.add_event("query.executed", vec![]);
    span.end();
}

/// Another manual span example with different attributes.
fn call_external_service(url: &str) {
    use opentelemetry::trace::Span;

    let mut span = span!(
        "http.client",
        kind: SpanKind::Client,
        "http.url" = url.to_owned(),
        "http.method" = "GET"
    );

    println!("   Calling: {url}");
    std::thread::sleep(Duration::from_millis(30));

    span.set_attribute(opentelemetry::KeyValue::new("http.status_code", 200i64));
    span.end();
}
