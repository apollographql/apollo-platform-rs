//! Per-user gateway session.
//!
//! Manages downstream MCP connections for a single user session, with lazy
//! connection initialization and reconnection on failure.

use std::{collections::HashMap, sync::Arc};

use apollo_opentelemetry::{span_attr, traced};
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
    #[traced("mcp.session.ensure_connected")]
    async fn ensure_connected(
        &mut self,
        #[attr("mcp.server")] server: &str,
    ) -> Result<&DownstreamConnection, SessionError> {
        if !self.downstream.contains_key(server) {
            let config = self
                .config
                .get(server)
                .ok_or_else(|| SessionError::UnknownServer {
                    server: server.to_string(),
                })?;

            if !self.claims.has_all_claims(&config.required_claims) {
                return Err(SessionError::AccessDenied {
                    server: server.to_string(),
                });
            }

            span_attr!("server.address" = config.url);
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
    #[traced("mcp.session.list_tools")]
    pub async fn list_tools(&mut self) -> Vec<Tool> {
        let servers: Vec<_> = self
            .accessible_servers()
            .map(|(name, _)| name.clone())
            .collect();

        span_attr!("servers.accessible" = servers.len() as i64);
        let mut all_tools = Vec::new();

        for server_name in servers {
            match self.ensure_connected(&server_name).await {
                Ok(conn) => match conn.list_tools().await {
                    Ok(tools) => all_tools.extend(tools),
                    Err(e) => {
                        log::warn!(
                            "failed to list tools, reconnecting: server={server_name}, error={e}"
                        );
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
                    log::warn!("failed to connect: server={server_name}, error={e}");
                }
            }
        }

        span_attr!("tools.total" = all_tools.len() as i64);
        all_tools
    }

    /// Calls a tool on a downstream server.
    ///
    /// Uses persistent connections to ensure notifications are properly forwarded.
    #[traced("mcp.session.call_tool")]
    pub async fn call_tool(
        &mut self,
        #[attr("mcp.server")] server_name: &str,
        #[attr("tool.name")] tool_name: &str,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_error_display_unknown_server() {
        let error = SessionError::UnknownServer {
            server: "nonexistent".to_string(),
        };
        assert_eq!(error.to_string(), "unknown server: nonexistent");
    }

    #[test]
    fn session_error_display_access_denied() {
        let error = SessionError::AccessDenied {
            server: "protected".to_string(),
        };
        assert_eq!(error.to_string(), "access denied to server: protected");
    }

    #[test]
    fn session_error_display_connection() {
        let error = SessionError::Connection {
            server: "calculator".to_string(),
            message: "connection refused".to_string(),
        };
        assert_eq!(
            error.to_string(),
            "connection to calculator failed: connection refused"
        );
    }

    #[test]
    fn session_error_display_tool_call() {
        let error = SessionError::ToolCall {
            server: "calculator".to_string(),
            tool: "add".to_string(),
            message: "invalid arguments".to_string(),
        };
        assert_eq!(
            error.to_string(),
            "tool call calculator/add failed: invalid arguments"
        );
    }
}
