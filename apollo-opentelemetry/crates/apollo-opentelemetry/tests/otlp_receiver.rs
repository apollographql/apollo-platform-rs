//! Tests for the mock OTLP receiver itself, so a failure in an exporter test can be attributed to
//! the exporter rather than the fixture.

mod common;

use common::MockOtlpReceiver;
use opentelemetry_proto::tonic::collector::trace::v1::ExportTraceServiceRequest;
use opentelemetry_proto::tonic::common::v1::any_value::Value as AnyValueEnum;
use opentelemetry_proto::tonic::common::v1::{AnyValue, InstrumentationScope, KeyValue};
use opentelemetry_proto::tonic::resource::v1::Resource;
use opentelemetry_proto::tonic::trace::v1::{ResourceSpans, ScopeSpans, Span};
use prost::Message;

fn string_attr(key: &str, value: &str) -> KeyValue {
    KeyValue {
        key: key.to_string(),
        value: Some(AnyValue {
            value: Some(AnyValueEnum::StringValue(value.to_string())),
        }),
        ..Default::default()
    }
}

fn int_attr(key: &str, value: i64) -> KeyValue {
    KeyValue {
        key: key.to_string(),
        value: Some(AnyValue {
            value: Some(AnyValueEnum::IntValue(value)),
        }),
        ..Default::default()
    }
}

/// One span carrying a string and an integer attribute, under a resource with a service name.
fn request() -> ExportTraceServiceRequest {
    ExportTraceServiceRequest {
        resource_spans: vec![ResourceSpans {
            resource: Some(Resource {
                attributes: vec![string_attr("service.name", "my-service")],
                ..Default::default()
            }),
            scope_spans: vec![ScopeSpans {
                scope: Some(InstrumentationScope::default()),
                spans: vec![Span {
                    name: "http.server.request".to_string(),
                    kind: 2,
                    attributes: vec![
                        string_attr("operation.name", "http.server.request"),
                        int_attr("_dd.measured", 1),
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
    }
}

async fn post_traces(receiver: &MockOtlpReceiver, body: Vec<u8>) -> reqwest::Response {
    reqwest::Client::new()
        .post(format!("{}/v1/traces", receiver.endpoint()))
        .header("Content-Type", "application/x-protobuf")
        .body(body)
        .send()
        .await
        .expect("request succeeded")
}

#[tokio::test]
async fn http_captures_span_name_kind_and_attributes() {
    let receiver = MockOtlpReceiver::spawn_http().await;

    let response = post_traces(&receiver, request().encode_to_vec()).await;
    assert_eq!(response.status(), 200);

    let spans = receiver.captured_spans();
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].name, "http.server.request");
    assert_eq!(spans[0].kind, 2);
    assert_eq!(
        spans[0]
            .attributes
            .get("operation.name")
            .map(String::as_str),
        Some("http.server.request")
    );
    // Numeric attributes are rendered as text so tests compare them uniformly.
    assert_eq!(
        spans[0].attributes.get("_dd.measured").map(String::as_str),
        Some("1")
    );
    assert_eq!(
        spans[0]
            .resource_attributes
            .get("service.name")
            .map(String::as_str),
        Some("my-service")
    );
}

#[tokio::test]
async fn http_rejects_a_body_that_is_not_protobuf() {
    let receiver = MockOtlpReceiver::spawn_http().await;

    let response = post_traces(&receiver, b"not protobuf".to_vec()).await;

    assert_eq!(response.status(), 400);
    assert!(receiver.captured_spans().is_empty());
}

#[tokio::test]
async fn http_returns_the_configured_status_and_still_captures() {
    let receiver = MockOtlpReceiver::spawn_http().await;
    receiver.set_response_status(503);

    let response = post_traces(&receiver, request().encode_to_vec()).await;

    assert_eq!(response.status(), 503);
    assert_eq!(
        receiver.captured_spans().len(),
        1,
        "a rejected export should still record what the exporter sent"
    );
}

#[tokio::test]
async fn http_captures_request_headers() {
    let receiver = MockOtlpReceiver::spawn_http().await;

    reqwest::Client::new()
        .post(format!("{}/v1/traces", receiver.endpoint()))
        .header("Content-Type", "application/x-protobuf")
        .header("DD-API-KEY", "secret")
        .body(request().encode_to_vec())
        .send()
        .await
        .expect("request succeeded");

    let headers = receiver.captured_headers();
    assert_eq!(headers.len(), 1);
    // Keys are lowercased, so a test need not guess the casing an exporter chose.
    assert_eq!(
        headers[0].get("dd-api-key").map(String::as_str),
        Some("secret")
    );
}

#[tokio::test]
async fn grpc_captures_request_metadata() {
    use opentelemetry_proto::tonic::collector::trace::v1::trace_service_client::TraceServiceClient;

    let receiver = MockOtlpReceiver::spawn_grpc().await;
    let mut client = TraceServiceClient::connect(receiver.endpoint())
        .await
        .expect("connected to the gRPC receiver");

    let mut req = tonic::Request::new(request());
    req.metadata_mut()
        .insert("dd-api-key", "secret".parse().unwrap());
    client.export(req).await.expect("export accepted");

    let headers = receiver.captured_headers();
    assert_eq!(headers.len(), 1);
    assert_eq!(
        headers[0].get("dd-api-key").map(String::as_str),
        Some("secret")
    );
}

#[tokio::test]
async fn clear_resets_captured_spans_and_headers() {
    let receiver = MockOtlpReceiver::spawn_http().await;

    post_traces(&receiver, request().encode_to_vec()).await;
    assert_eq!(receiver.captured_spans().len(), 1);

    receiver.clear();
    assert!(receiver.captured_spans().is_empty());
    assert!(receiver.captured_headers().is_empty());
}

#[tokio::test]
async fn grpc_captures_the_same_span_shape_as_http() {
    use opentelemetry_proto::tonic::collector::trace::v1::trace_service_client::TraceServiceClient;

    let receiver = MockOtlpReceiver::spawn_grpc().await;
    let mut client = TraceServiceClient::connect(receiver.endpoint())
        .await
        .expect("connected to the gRPC receiver");

    client.export(request()).await.expect("export accepted");

    let spans = receiver.captured_spans();
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].name, "http.server.request");
    assert_eq!(
        spans[0].attributes.get("_dd.measured").map(String::as_str),
        Some("1")
    );
    assert_eq!(
        spans[0]
            .resource_attributes
            .get("service.name")
            .map(String::as_str),
        Some("my-service")
    );
}
