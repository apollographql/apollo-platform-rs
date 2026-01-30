//! Per-user gateway session.
//!
//! Manages downstream MCP connections for a single user session, with lazy
//! connection initialization and reconnection on failure.

use std::{collections::HashMap, sync::Arc};

use rmcp::{
    Peer, RoleServer,
    model::{CallToolResult, Tool},
};

use crate::auth::Claims;

use super::{downstream::DownstreamConnection, gateway::ServerConfig};

/// Per-user session managing downstream MCP connections.
pub(crate) struct GatewaySession {
    auth_header: Option<String>,
    claims: Claims,
    downstream: HashMap<String, DownstreamConnection>,
    config: Arc<HashMap<String, ServerConfig>>,
    upstream_peer: Peer<RoleServer>,
}

impl GatewaySession {
    /// Creates a new gateway session for the given claims and configuration.
    pub fn new(
        auth_header: Option<String>,
        claims: Claims,
        config: Arc<HashMap<String, ServerConfig>>,
        upstream_peer: Peer<RoleServer>,
    ) -> Self {
        Self {
            auth_header,
            claims,
            downstream: HashMap::new(),
            config,
            upstream_peer,
        }
    }

    /// Returns servers accessible by this session's claims.
    fn accessible_servers(&self) -> impl Iterator<Item = (&String, &ServerConfig)> {
        self.config
            .iter()
            .filter(|(_, config)| self.claims.has_all_claims(&config.required_claims))
    }

    /// Ensures a connection to the specified server exists, creating it if needed.
    async fn ensure_connected(
        &mut self,
        server: &str,
    ) -> Result<&DownstreamConnection, SessionError> {
        if !self.downstream.contains_key(server) {
            let config = self.config.get(server).ok_or(SessionError::UnknownServer {
                server: server.to_string(),
            })?;

            if !self.claims.has_all_claims(&config.required_claims) {
                return Err(SessionError::AccessDenied {
                    server: server.to_string(),
                });
            }

            let conn = DownstreamConnection::connect(
                server,
                &config.url,
                self.auth_header.clone(),
                self.upstream_peer.clone(),
            )
            .await
            .map_err(|e| SessionError::Connection {
                server: server.to_string(),
                message: e.to_string(),
            })?;

            self.downstream.insert(server.to_string(), conn);
        }

        Ok(self.downstream.get(server).unwrap())
    }

    /// Removes a connection, allowing it to be recreated on next access.
    fn remove_connection(&mut self, server: &str) {
        self.downstream.remove(server);
    }

    /// Lists tools from all accessible downstream servers.
    ///
    /// Tools are prefixed with their server name (e.g., "calculator/add").
    /// Failed connections are logged but don't fail the entire operation.
    pub async fn list_tools(&mut self) -> Vec<Tool> {
        let servers: Vec<_> = self
            .accessible_servers()
            .map(|(name, _)| name.clone())
            .collect();

        let mut all_tools = Vec::new();

        for server_name in servers {
            match self.ensure_connected(&server_name).await {
                Ok(conn) => match conn.list_tools().await {
                    Ok(tools) => all_tools.extend(tools),
                    Err(e) => {
                        tracing::warn!(server = %server_name, error = %e, "failed to list tools, reconnecting");
                        self.remove_connection(&server_name);

                        // Retry once after reconnection
                        if let Ok(conn) = self.ensure_connected(&server_name).await
                            && let Ok(tools) = conn.list_tools().await
                        {
                            all_tools.extend(tools);
                        }
                    }
                },
                Err(e) => {
                    tracing::warn!(server = %server_name, error = %e, "failed to connect");
                }
            }
        }

        all_tools
    }

    /// Calls a tool on a downstream server.
    ///
    /// Uses persistent connections to ensure notifications are properly forwarded.
    pub async fn call_tool(
        &mut self,
        server_name: &str,
        tool_name: &str,
        arguments: Option<serde_json::Map<String, serde_json::Value>>,
        task: Option<serde_json::Map<String, serde_json::Value>>,
    ) -> Result<CallToolResult, SessionError> {
        // Use persistent connection - this ensures notifications are forwarded
        let conn = self.ensure_connected(server_name).await?;

        conn.call_tool(tool_name, arguments, task)
            .await
            .map_err(|e| SessionError::ToolCall {
                server: server_name.to_string(),
                tool: tool_name.to_string(),
                message: e.to_string(),
            })
    }
}

/// Errors that can occur during session operations.
#[derive(Debug)]
pub(crate) enum SessionError {
    UnknownServer {
        server: String,
    },
    AccessDenied {
        server: String,
    },
    Connection {
        server: String,
        message: String,
    },
    ToolCall {
        server: String,
        tool: String,
        message: String,
    },
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownServer { server } => write!(f, "unknown server: {}", server),
            Self::AccessDenied { server } => {
                write!(f, "access denied to server: {}", server)
            }
            Self::Connection { server, message } => {
                write!(f, "connection to {} failed: {}", server, message)
            }
            Self::ToolCall {
                server,
                tool,
                message,
            } => {
                write!(f, "tool call {}/{} failed: {}", server, tool, message)
            }
        }
    }
}

impl std::error::Error for SessionError {}
