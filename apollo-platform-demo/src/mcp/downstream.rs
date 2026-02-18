//! Downstream MCP connection manager.
//!
//! Manages persistent connections to downstream MCP servers with trace propagation.

use crate::mcp::client::TowerHttpClient;
use apollo_opentelemetry::tower::ServiceBuilderExt;
use apollo_opentelemetry::{default_instrumentation_scope, span_attr, traced};
use opentelemetry::KeyValue;
use opentelemetry::trace::{SpanBuilder, SpanKind};
use opentelemetry_sdk::propagation::TraceContextPropagator;
use rmcp::{
    ClientHandler, Peer, RoleClient, RoleServer,
    model::{CallToolRequestParam, CallToolResult, ListToolsResult, Tool},
    service::{NotificationContext, RunningService, ServiceExt},
    transport::streamable_http_client::{
        StreamableHttpClientTransport, StreamableHttpClientTransportConfig,
    },
};
use tower::ServiceBuilder;
use tower_reqwest::HttpClientLayer;

/// Forwards notifications from a downstream server to the upstream client.
pub(crate) struct NotificationForwarder {
    server_name: String,
    upstream_peer: Peer<RoleServer>,
}

impl ClientHandler for NotificationForwarder {
    async fn on_tool_list_changed(&self, _context: NotificationContext<RoleClient>) {
        log::debug!(
            "forwarding tool list changed notification: server={}",
            self.server_name
        );
        if let Err(e) = self.upstream_peer.notify_tool_list_changed().await {
            log::warn!(
                "failed to forward tool list changed notification: server={}, error={e}",
                self.server_name
            );
        }
    }
}

/// A persistent connection to a downstream MCP server.
pub(crate) struct DownstreamConnection {
    server_name: String,
    client: RunningService<RoleClient, NotificationForwarder>,
}

impl DownstreamConnection {
    /// Connects to a downstream MCP server with notification forwarding and trace propagation.
    ///
    /// The connection automatically propagates W3C Trace Context headers (`traceparent`,
    /// `tracestate`) to downstream servers, enabling distributed tracing across MCP calls.
    #[traced("mcp.downstream.connect", kind: SpanKind::Client)]
    pub async fn connect(
        // @readme:attr-param
        #[attr("mcp.server")] server_name: &str,
        #[attr("server.address")] url: &str,
        auth_header: Option<String>,
        upstream_peer: Peer<RoleServer>,
    ) -> Result<Self, ConnectionError> {
        // Create HTTP client with trace context propagation
        let http_service = ServiceBuilder::new()
            .traced(
                default_instrumentation_scope!(),
                |req: &http::Request<reqwest::Body>| {
                    SpanBuilder::from_name("http.client")
                        .with_kind(SpanKind::Client)
                        .with_attributes([
                            KeyValue::new("http.request.method", req.method().as_str().to_owned()),
                            KeyValue::new("url.full", req.uri().to_string()),
                        ])
                },
            )
            .record_result()
            .http_client_propagation(TraceContextPropagator::new()) // @readme:client-propagation
            .layer(HttpClientLayer)
            .service(reqwest::Client::new());

        let client = TowerHttpClient::new(http_service);

        let transport = StreamableHttpClientTransport::with_client(
            client,
            StreamableHttpClientTransportConfig {
                uri: url.into(),
                auth_header,
                ..Default::default()
            },
        );

        let forwarder = NotificationForwarder {
            server_name: server_name.to_string(),
            upstream_peer,
        };

        let client = forwarder.serve(transport).await.map_err(|e| {
            log::warn!("failed to connect to downstream server: server={server_name}, error={e}");
            ConnectionError::Connect(e.to_string())
        })?;

        Ok(Self {
            server_name: server_name.to_string(),
            client,
        })
    }

    /// Lists tools from the downstream server with server name prefix.
    #[traced("mcp.downstream.list_tools", kind: SpanKind::Client, "mcp.server" = self.server_name.as_str())]
    pub async fn list_tools(&self) -> Result<Vec<Tool>, ConnectionError> {
        let result: ListToolsResult =
            self.client
                .list_tools(Default::default())
                .await
                .map_err(|e| {
                    log::warn!(
                        "failed to list tools: server={}, error={e}",
                        self.server_name
                    );
                    ConnectionError::Request(e.to_string())
                })?;

        let prefixed_tools: Vec<_> = result
            .tools
            .into_iter()
            .map(|mut tool| {
                tool.name = format!("{}/{}", self.server_name, tool.name).into();
                tool.description = tool
                    .description
                    .map(|d| format!("[{}] {}", self.server_name, d).into());
                tool
            })
            .collect();

        span_attr!("tools.count" = prefixed_tools.len() as i64);
        Ok(prefixed_tools)
    }

    /// Calls a tool on the downstream server.
    #[traced("mcp.downstream.call_tool", kind: SpanKind::Client, "mcp.server" = self.server_name.as_str())]
    pub async fn call_tool(
        &self,
        #[attr("tool.name")] tool_name: &str,
        arguments: Option<serde_json::Map<String, serde_json::Value>>,
        task: Option<serde_json::Map<String, serde_json::Value>>,
    ) -> Result<CallToolResult, ConnectionError> {
        self.client
            .call_tool(CallToolRequestParam {
                name: tool_name.to_string().into(),
                arguments,
                task,
            })
            .await
            .map_err(|e| {
                log::warn!(
                    "tool call failed: server={}, tool={tool_name}, error={e}",
                    self.server_name
                );
                ConnectionError::Request(e.to_string())
            })
    }
}

/// Errors that can occur when managing downstream connections.
#[derive(Debug)]
pub(crate) enum ConnectionError {
    Connect(String),
    Request(String),
}

impl std::fmt::Display for ConnectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Connect(msg) => write!(f, "connection failed: {}", msg),
            Self::Request(msg) => write!(f, "request failed: {}", msg),
        }
    }
}

impl std::error::Error for ConnectionError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_error_display_connect() {
        let error = ConnectionError::Connect("connection refused".to_string());
        assert_eq!(error.to_string(), "connection failed: connection refused");
    }

    #[test]
    fn connection_error_display_request() {
        let error = ConnectionError::Request("timeout".to_string());
        assert_eq!(error.to_string(), "request failed: timeout");
    }
}
