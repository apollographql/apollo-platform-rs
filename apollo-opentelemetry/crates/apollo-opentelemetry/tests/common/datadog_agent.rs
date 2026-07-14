//! Mock Datadog agent for integration testing.
//!
//! Binds to a port-0 TCP listener and handles both Datadog trace intake
//! protocols: `POST /v0.4/traces` (named-field msgpack) and `POST /v0.5/traces`
//! (string-table msgpack). Call [`MockDatadogAgent::spawn`] in your test, point
//! the exporter at [`MockDatadogAgent::endpoint`], and inspect the captured spans
//! afterwards.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::routing::post;
use serde::Deserialize;

/// A single span captured from the Datadog agent protocol.
#[derive(Clone, Debug)]
pub struct CapturedSpan {
    /// Operation name (`name` field in the Datadog wire format).
    pub name: String,
    /// Resource name (`resource` field).
    pub resource: String,
    /// Service name (`service` field).
    pub service: String,
    /// String tags (`meta` field).
    pub meta: HashMap<String, String>,
    /// Numeric metrics (`metrics` field), including `_sampling_priority_v1`
    /// and `_dd.measured`.
    pub metrics: HashMap<String, f64>,
}

// ── v0.4 wire types ──────────────────────────────────────────────────────────

/// Datadog v0.3/v0.4 wire-format span (msgpack-encoded named-field map).
#[derive(Debug, Deserialize)]
struct WireSpanV04 {
    #[serde(default)]
    name: String,
    #[serde(default)]
    resource: String,
    #[serde(default)]
    service: String,
    #[serde(default)]
    meta: HashMap<String, String>,
    #[serde(default)]
    metrics: HashMap<String, f64>,
}

impl From<WireSpanV04> for CapturedSpan {
    fn from(w: WireSpanV04) -> Self {
        CapturedSpan {
            name: w.name,
            resource: w.resource,
            service: w.service,
            meta: w.meta,
            metrics: w.metrics,
        }
    }
}

// ── v0.5 wire types ──────────────────────────────────────────────────────────
//
// The v0.5 payload is a 2-element msgpack array:
//   [string_table: [String], traces: [[[Span]]]]
//
// Each span is a 12-element array:
//   [service, name, resource, trace_id, span_id, parent_id,
//    start, duration, error, meta, metrics, type]
//
// "service", "name", "resource", and "type" are u32 indices into string_table.
// "meta" is map[u32 → u32] (both key and value are string_table indices).
// "metrics" is map[u32 → f64] (key is a string_table index).

type WireSpanV05 = (
    u32,               // 0: service index
    u32,               // 1: name index
    u32,               // 2: resource index
    u64,               // 3: trace_id
    u64,               // 4: span_id
    u64,               // 5: parent_id
    i64,               // 6: start (ns since epoch)
    i64,               // 7: duration (ns)
    i32,               // 8: error
    HashMap<u32, u32>, // 9: meta  (key index → value index)
    HashMap<u32, f64>, // 10: metrics (key index → value)
    u32,               // 11: type index
);

#[derive(Deserialize)]
struct WirePayloadV05(Vec<String>, Vec<Vec<WireSpanV05>>);

fn v05_span_to_captured(span: WireSpanV05, dict: &[String]) -> CapturedSpan {
    let get = |idx: u32| -> String { dict.get(idx as usize).cloned().unwrap_or_default() };
    CapturedSpan {
        service: get(span.0),
        name: get(span.1),
        resource: get(span.2),
        meta: span.9.into_iter().map(|(k, v)| (get(k), get(v))).collect(),
        metrics: span.10.into_iter().map(|(k, v)| (get(k), v)).collect(),
    }
}

// ── Shared server state ───────────────────────────────────────────────────────

#[derive(Clone)]
struct AgentState {
    spans: Arc<Mutex<Vec<CapturedSpan>>>,
    rate_by_service: Arc<Mutex<HashMap<String, f64>>>,
}

// ── Public API ────────────────────────────────────────────────────────────────

/// Mock Datadog agent that captures trace payloads sent over the native msgpack
/// protocol.
///
/// Handles both `POST /v0.4/traces` (named-field encoding) and
/// `POST /v0.5/traces` (string-table encoding).
///
/// Spawn one per test, point your exporter's endpoint at [`MockDatadogAgent::endpoint`],
/// and read the results from [`MockDatadogAgent::captured_spans`].
pub struct MockDatadogAgent {
    addr: SocketAddr,
    state: AgentState,
}

impl MockDatadogAgent {
    /// Spawn the mock agent on a kernel-assigned port and return immediately.
    ///
    /// The agent runs for the life of the returned value; dropping it does not
    /// shut the server down, but the port is released when the process exits.
    pub async fn spawn() -> Self {
        let state = AgentState {
            spans: Arc::new(Mutex::new(Vec::new())),
            rate_by_service: Arc::new(Mutex::new(HashMap::new())),
        };

        let router = Router::new()
            .route("/v0.4/traces", post(handle_traces_v04))
            .route("/v0.5/traces", post(handle_traces_v05))
            .with_state(state.clone());

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });

        MockDatadogAgent { addr, state }
    }

    /// Returns the base URL for the agent endpoint (e.g. `http://127.0.0.1:PORT`).
    ///
    /// Pass this to the exporter's endpoint configuration.
    pub fn endpoint(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Returns all spans captured since the agent was spawned (or since the
    /// last call to [`MockDatadogAgent::clear`]).
    pub fn captured_spans(&self) -> Vec<CapturedSpan> {
        self.state.spans.lock().unwrap().clone()
    }

    /// Clears all captured spans.
    pub fn clear(&self) {
        self.state.spans.lock().unwrap().clear();
    }

    /// Sets the `rate_by_service` map returned in agent flush responses.
    ///
    /// The map key is `"service:env"` and the value is a sampling rate in
    /// `[0.0, 1.0]`. Setting an empty map causes the agent to respond with
    /// `{"rate_by_service": {}}`, which callers should treat as "no rates".
    pub fn set_rate_by_service(&self, rates: HashMap<String, f64>) {
        *self.state.rate_by_service.lock().unwrap() = rates;
    }
}

// ── Route handlers ────────────────────────────────────────────────────────────

async fn handle_traces_v04(
    State(state): State<AgentState>,
    body: Bytes,
) -> axum::response::Response {
    let traces: Vec<Vec<WireSpanV04>> = match rmp_serde::from_slice(&body) {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!("mock agent (v0.4): failed to decode msgpack payload: {e}");
            return axum::response::Response::builder()
                .status(400)
                .body(axum::body::Body::empty())
                .unwrap();
        }
    };

    {
        let mut spans = state.spans.lock().unwrap();
        for trace in traces {
            spans.extend(trace.into_iter().map(CapturedSpan::from));
        }
    }

    json_rate_response(&state)
}

async fn handle_traces_v05(
    State(state): State<AgentState>,
    body: Bytes,
) -> axum::response::Response {
    let WirePayloadV05(dict, traces) = match rmp_serde::from_slice(&body) {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!("mock agent (v0.5): failed to decode msgpack payload: {e}");
            return axum::response::Response::builder()
                .status(400)
                .body(axum::body::Body::empty())
                .unwrap();
        }
    };

    {
        let mut spans = state.spans.lock().unwrap();
        for trace in traces {
            spans.extend(trace.into_iter().map(|s| v05_span_to_captured(s, &dict)));
        }
    }

    json_rate_response(&state)
}

fn json_rate_response(state: &AgentState) -> axum::response::Response {
    let rates = state.rate_by_service.lock().unwrap().clone();
    let body = serde_json::json!({ "rate_by_service": rates }).to_string();
    axum::response::Response::builder()
        .status(200)
        .header("Content-Type", "application/json")
        .body(axum::body::Body::from(body))
        .unwrap()
}
