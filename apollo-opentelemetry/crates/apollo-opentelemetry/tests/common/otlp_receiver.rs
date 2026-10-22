//! Mock OTLP receiver for integration testing.
//!
//! Accepts OTLP trace exports over either transport — HTTP/protobuf via
//! [`MockOtlpReceiver::spawn_http`], gRPC via [`MockOtlpReceiver::spawn_grpc`] — decodes them, and
//! exposes each span for assertion. Point an exporter's endpoint at
//! [`MockOtlpReceiver::endpoint`] and read the results from
//! [`MockOtlpReceiver::captured_spans`].

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::post;
use opentelemetry_proto::tonic::collector::trace::v1::{
    ExportTraceServiceRequest, ExportTraceServiceResponse,
};
use opentelemetry_proto::tonic::common::v1::any_value::Value as AnyValueEnum;
use opentelemetry_proto::tonic::common::v1::{AnyValue, KeyValue};
use prost::Message;

/// A single span captured from an OTLP export.
#[derive(Clone, Debug)]
pub struct CapturedOtlpSpan {
    /// Span name, which is the OTLP `name` field.
    pub name: String,
    /// Span kind as the OTLP enum value: 2 is Server, 3 is Client.
    pub kind: i32,
    /// Span attributes, with values rendered as strings.
    pub attributes: HashMap<String, String>,
    /// Attributes of the resource the span was exported under.
    pub resource_attributes: HashMap<String, String>,
}

// OTLP attribute values are a union; tests only ever compare them as text.
fn render(value: &Option<AnyValue>) -> String {
    match value.as_ref().and_then(|v| v.value.as_ref()) {
        Some(AnyValueEnum::StringValue(s)) => s.clone(),
        Some(AnyValueEnum::IntValue(i)) => i.to_string(),
        Some(AnyValueEnum::DoubleValue(d)) => d.to_string(),
        Some(AnyValueEnum::BoolValue(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn to_map(attributes: &[KeyValue]) -> HashMap<String, String> {
    attributes
        .iter()
        .map(|kv| (kv.key.clone(), render(&kv.value)))
        .collect()
}

fn collect(request: ExportTraceServiceRequest, into: &mut Vec<CapturedOtlpSpan>) {
    for resource_spans in request.resource_spans {
        let resource_attributes = resource_spans
            .resource
            .as_ref()
            .map(|r| to_map(&r.attributes))
            .unwrap_or_default();
        for scope_spans in resource_spans.scope_spans {
            for span in scope_spans.spans {
                into.push(CapturedOtlpSpan {
                    name: span.name,
                    kind: span.kind,
                    attributes: to_map(&span.attributes),
                    resource_attributes: resource_attributes.clone(),
                });
            }
        }
    }
}

#[derive(Clone, Default)]
struct ReceiverState {
    spans: Arc<Mutex<Vec<CapturedOtlpSpan>>>,
    headers: Arc<Mutex<Vec<HashMap<String, String>>>>,
    response_status: Arc<Mutex<u16>>,
}

impl ReceiverState {
    fn new() -> Self {
        Self {
            spans: Arc::new(Mutex::new(Vec::new())),
            headers: Arc::new(Mutex::new(Vec::new())),
            response_status: Arc::new(Mutex::new(200)),
        }
    }
}

/// Mock OTLP receiver that captures exported spans.
///
/// Spawn one per test. The server runs as a task on the test's Tokio runtime: dropping the returned
/// value does not stop it, but it stops and frees its port when that runtime shuts down.
pub struct MockOtlpReceiver {
    addr: SocketAddr,
    state: ReceiverState,
}

impl MockOtlpReceiver {
    /// Spawn a receiver speaking OTLP over HTTP with protobuf bodies.
    ///
    /// Serves the standard signal paths. Exporters that append `/v1/traces` themselves and
    /// exporters that leave the path to `opentelemetry-otlp` both reach it.
    pub async fn spawn_http() -> Self {
        let state = ReceiverState::new();
        let traces = post(handle_traces);
        let drain = post(|| async { protobuf_ok(Vec::new()) });
        let router = Router::new()
            .route("/v1/traces", traces.clone())
            // An endpoint configured with a trailing slash yields a doubled separator.
            .route("//v1/traces", traces)
            .route("/v1/logs", drain.clone())
            .route("/v1/metrics", drain)
            .with_state(state.clone());

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });

        MockOtlpReceiver { addr, state }
    }

    /// Spawn a receiver speaking OTLP over gRPC, without TLS.
    ///
    /// Only [`MockOtlpReceiver::spawn_http`] honours [`MockOtlpReceiver::set_response_status`].
    pub async fn spawn_grpc() -> Self {
        use opentelemetry_proto::tonic::collector::trace::v1::trace_service_server::TraceServiceServer;

        let state = ReceiverState::new();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let service = GrpcTraceService {
            state: state.clone(),
        };
        tokio::spawn(async move {
            tonic::transport::Server::builder()
                .add_service(TraceServiceServer::new(service))
                .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
                .await
                .unwrap();
        });

        MockOtlpReceiver { addr, state }
    }

    /// Returns the base URL for the receiver (e.g. `http://127.0.0.1:PORT`).
    pub fn endpoint(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Returns every span captured since the receiver was spawned, or since the last
    /// [`MockOtlpReceiver::clear`].
    pub fn captured_spans(&self) -> Vec<CapturedOtlpSpan> {
        self.state.spans.lock().unwrap().clone()
    }

    /// Returns the metadata of each export received, lowercased, one entry per request.
    ///
    /// Use this to assert on credentials an exporter injects, such as `dd-api-key`. gRPC request
    /// metadata is reported the same way as HTTP headers.
    pub fn captured_headers(&self) -> Vec<HashMap<String, String>> {
        self.state.headers.lock().unwrap().clone()
    }

    /// Clears the captured spans and headers.
    pub fn clear(&self) {
        self.state.spans.lock().unwrap().clear();
        self.state.headers.lock().unwrap().clear();
    }

    /// Makes subsequent HTTP exports respond with `status`, so a test can make them fail and recover.
    ///
    /// The payload is still decoded and captured, so a test can assert what the exporter sent
    /// before the failure.
    pub fn set_response_status(&self, status: u16) {
        *self.state.response_status.lock().unwrap() = status;
    }
}

fn protobuf_ok(body: Vec<u8>) -> axum::response::Response {
    axum::response::Response::builder()
        .status(200)
        .header("Content-Type", "application/x-protobuf")
        .body(axum::body::Body::from(body))
        .unwrap()
}

async fn handle_traces(
    State(state): State<ReceiverState>,
    headers: HeaderMap,
    body: Bytes,
) -> axum::response::Response {
    state.headers.lock().unwrap().push(
        headers
            .iter()
            .map(|(k, v)| {
                (
                    k.as_str().to_ascii_lowercase(),
                    v.to_str().unwrap_or_default().to_string(),
                )
            })
            .collect(),
    );

    match ExportTraceServiceRequest::decode(body) {
        Ok(request) => collect(request, &mut state.spans.lock().unwrap()),
        Err(e) => {
            tracing::warn!("mock OTLP receiver: could not decode protobuf body: {e}");
            return axum::response::Response::builder()
                .status(400)
                .body(axum::body::Body::empty())
                .unwrap();
        }
    }

    let status = *state.response_status.lock().unwrap();
    if status != 200 {
        return axum::response::Response::builder()
            .status(status)
            .body(axum::body::Body::empty())
            .unwrap();
    }
    protobuf_ok(ExportTraceServiceResponse::default().encode_to_vec())
}

struct GrpcTraceService {
    state: ReceiverState,
}

#[tonic::async_trait]
impl opentelemetry_proto::tonic::collector::trace::v1::trace_service_server::TraceService
    for GrpcTraceService
{
    async fn export(
        &self,
        request: tonic::Request<ExportTraceServiceRequest>,
    ) -> Result<tonic::Response<ExportTraceServiceResponse>, tonic::Status> {
        self.state.headers.lock().unwrap().push(
            request
                .metadata()
                .iter()
                .filter_map(|kv| match kv {
                    tonic::metadata::KeyAndValueRef::Ascii(k, v) => Some((
                        k.as_str().to_ascii_lowercase(),
                        v.to_str().unwrap_or_default().to_string(),
                    )),
                    tonic::metadata::KeyAndValueRef::Binary(_, _) => None,
                })
                .collect(),
        );
        collect(request.into_inner(), &mut self.state.spans.lock().unwrap());
        Ok(tonic::Response::new(ExportTraceServiceResponse::default()))
    }
}
