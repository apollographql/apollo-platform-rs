mod common;

use std::collections::HashMap;

use common::MockDatadogAgent;
use serde::Serialize;

/// A minimal span in the Datadog v0.4 wire format, used to build test payloads.
#[derive(Serialize)]
struct TestSpan {
    name: String,
    resource: String,
    service: String,
    trace_id: u64,
    span_id: u64,
    parent_id: u64,
    start: i64,
    duration: i64,
    error: i32,
    meta: HashMap<String, String>,
    metrics: HashMap<String, f64>,
}

fn make_span(name: &str, resource: &str, service: &str) -> TestSpan {
    TestSpan {
        name: name.to_string(),
        resource: resource.to_string(),
        service: service.to_string(),
        trace_id: 1,
        span_id: 2,
        parent_id: 0,
        start: 0,
        duration: 1_000_000,
        error: 0,
        meta: HashMap::new(),
        metrics: HashMap::new(),
    }
}

/// Encode a list of traces (each trace is a list of spans) into the Datadog
/// v0.4 msgpack wire format.
fn encode_traces(traces: Vec<Vec<TestSpan>>) -> Vec<u8> {
    rmp_serde::encode::to_vec_named(&traces).unwrap()
}

/// Send a raw payload to the mock agent's `/v0.4/traces` endpoint and return
/// the parsed JSON response body.
async fn post_traces(agent: &MockDatadogAgent, payload: Vec<u8>) -> serde_json::Value {
    let client = reqwest::Client::new();
    let resp = client
        .post(format!("{}/v0.4/traces", agent.endpoint()))
        .header("Content-Type", "application/msgpack")
        .body(payload)
        .send()
        .await
        .expect("request succeeded");
    assert_eq!(resp.status(), 200);
    resp.json().await.expect("JSON response")
}

#[tokio::test]
async fn captures_spans_from_msgpack_payload() {
    let agent = MockDatadogAgent::spawn().await;

    let mut meta = HashMap::new();
    meta.insert("http.method".to_string(), "GET".to_string());

    let mut metrics = HashMap::new();
    metrics.insert("_sampling_priority_v1".to_string(), 1.0_f64);

    let mut span = make_span("test.operation", "GET /ping", "test-service");
    span.meta = meta;
    span.metrics = metrics;

    let payload = encode_traces(vec![vec![span]]);
    post_traces(&agent, payload).await;

    let spans = agent.captured_spans();
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].name, "test.operation");
    assert_eq!(spans[0].resource, "GET /ping");
    assert_eq!(spans[0].service, "test-service");
    assert_eq!(
        spans[0].meta.get("http.method").map(|s| s.as_str()),
        Some("GET")
    );
    assert_eq!(
        spans[0].metrics.get("_sampling_priority_v1").copied(),
        Some(1.0)
    );
}

#[tokio::test]
async fn captures_spans_from_multiple_traces() {
    let agent = MockDatadogAgent::spawn().await;

    let traces = vec![
        vec![make_span("span-a", "/a", "svc-a")],
        vec![
            make_span("span-b", "/b", "svc-b"),
            make_span("span-c", "/c", "svc-b"),
        ],
    ];
    let payload = encode_traces(traces);
    post_traces(&agent, payload).await;

    let spans = agent.captured_spans();
    assert_eq!(spans.len(), 3);
    assert!(spans.iter().any(|s| s.name == "span-a"));
    assert!(spans.iter().any(|s| s.name == "span-b"));
    assert!(spans.iter().any(|s| s.name == "span-c"));
}

#[tokio::test]
async fn returns_configured_rate_by_service() {
    let agent = MockDatadogAgent::spawn().await;

    let mut rates = HashMap::new();
    rates.insert("test-service:prod".to_string(), 0.5);
    agent.set_rate_by_service(rates);

    let payload = encode_traces(vec![vec![make_span("op", "/", "test-service")]]);
    let body = post_traces(&agent, payload).await;

    let rate = body["rate_by_service"]["test-service:prod"]
        .as_f64()
        .expect("rate present in response");
    assert!((rate - 0.5).abs() < f64::EPSILON);
}

#[tokio::test]
async fn clear_resets_captured_spans() {
    let agent = MockDatadogAgent::spawn().await;

    let payload = encode_traces(vec![vec![make_span("before-clear", "/", "svc")]]);
    post_traces(&agent, payload).await;
    assert_eq!(agent.captured_spans().len(), 1);

    agent.clear();
    assert_eq!(agent.captured_spans().len(), 0);
}
