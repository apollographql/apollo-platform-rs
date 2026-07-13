//! Mock Datadog agent for integration testing.
//!
//! Binds to a port-0 TCP listener and handles the Datadog trace intake
//! protocol (`POST /v0.4/traces`). Call [`MockDatadogAgent::spawn`] in your
//! test, point the exporter at [`MockDatadogAgent::endpoint`], and inspect the
//! captured spans afterwards.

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

/// Datadog v0.4 wire-format span (msgpack-encoded map with string keys).
#[derive(Debug, Deserialize)]
struct WireSpan {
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

impl From<WireSpan> for CapturedSpan {
    fn from(w: WireSpan) -> Self {
        CapturedSpan {
            name: w.name,
            resource: w.resource,
            service: w.service,
            meta: w.meta,
            metrics: w.metrics,
        }
    }
}

#[derive(Clone)]
struct AgentState {
    spans: Arc<Mutex<Vec<CapturedSpan>>>,
    rate_by_service: Arc<Mutex<HashMap<String, f64>>>,
}

/// Mock Datadog agent that captures trace payloads sent over the native msgpack
/// protocol (`POST /v0.4/traces`).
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
            .route("/v0.4/traces", post(handle_traces))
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

async fn handle_traces(State(state): State<AgentState>, body: Bytes) -> axum::response::Response {
    // The Datadog v0.4 payload is msgpack-encoded as Vec<Vec<WireSpan>>.
    let traces: Vec<Vec<WireSpan>> = match rmp_serde::from_slice(&body) {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!("mock agent: failed to decode msgpack payload: {e}");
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

    let rates = state.rate_by_service.lock().unwrap().clone();
    let body = serde_json::json!({ "rate_by_service": rates }).to_string();
    axum::response::Response::builder()
        .status(200)
        .header("Content-Type", "application/json")
        .body(axum::body::Body::from(body))
        .unwrap()
}
