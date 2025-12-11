//! Downstream MCP connection manager.
//!
//! Manages persistent connections to downstream MCP servers.

use rmcp::{
    ClientHandler, Peer, RoleClient, RoleServer,
    model::{CallToolRequestParam, CallToolResult, ListToolsResult, Tool},
    service::{NotificationContext, RunningService, ServiceExt},
    transport::streamable_http_client::{
        StreamableHttpClientTransport, StreamableHttpClientTransportConfig,
    },
};

/// Forwards notifications from a downstream server to the upstream client.
pub(crate) struct NotificationForwarder {
    server_name: String,
    upstream_peer: Peer<RoleServer>,
}

impl ClientHandler for NotificationForwarder {
    async fn on_tool_list_changed(&self, _context: NotificationContext<RoleClient>) {
        tracing::debug!(server = %self.server_name, "forwarding tool list changed notification");
        if let Err(e) = self.upstream_peer.notify_tool_list_changed().await {
            tracing::warn!(
                server = %self.server_name,
                error = %e,
                "failed to forward tool list changed notification"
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
    /// Connects to a downstream MCP server with notification forwarding.
    pub async fn connect(
        server_name: &str,
        url: &str,
        auth_header: Option<String>,
        upstream_peer: Peer<RoleServer>,
    ) -> Result<Self, ConnectionError> {
        let transport =
            StreamableHttpClientTransport::from_config(StreamableHttpClientTransportConfig {
                uri: url.into(),
                auth_header,
                ..Default::default()
            });

        let forwarder = NotificationForwarder {
            server_name: server_name.to_string(),
            upstream_peer,
        };

        let client = forwarder.serve(transport).await.map_err(|e| {
            tracing::warn!(server = %server_name, error = %e, "failed to connect to downstream server");
            ConnectionError::Connect(e.to_string())
        })?;

        Ok(Self {
            server_name: server_name.to_string(),
            client,
        })
    }

    /// Lists tools from the downstream server with server name prefix.
    pub async fn list_tools(&self) -> Result<Vec<Tool>, ConnectionError> {
        let result: ListToolsResult =
            self.client
                .list_tools(Default::default())
                .await
                .map_err(|e| {
                    tracing::warn!(server = %self.server_name, error = %e, "failed to list tools");
                    ConnectionError::Request(e.to_string())
                })?;

        let prefixed_tools = result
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

        Ok(prefixed_tools)
    }

    /// Calls a tool on the downstream server.
    pub async fn call_tool(
        &self,
        tool_name: &str,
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
                tracing::warn!(
                    server = %self.server_name,
                    tool = %tool_name,
                    error = %e,
                    "tool call failed"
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
