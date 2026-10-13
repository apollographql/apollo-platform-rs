//! MCP Gateway implementation.
//!
//! Aggregates tools from multiple downstream MCP servers and filters based on JWT claims.

use std::{borrow::Cow, collections::HashMap, sync::Arc};

use apollo_opentelemetry::__private::opentelemetry::trace::SpanKind;
use apollo_opentelemetry::{span_attr, traced};
use http::request::Parts;
use opentelemetry::trace::FutureExt as _;
use rmcp::{
    RoleServer, ServerHandler,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, DiscoverRequestMethod,
        DiscoverResult, ErrorData as McpError, Implementation, InitializeResult, ListToolsResult,
        PaginatedRequestParams, ProtocolVersion, ServerCapabilities, ServerConfig,
    },
    service::RequestContext,
};
use tokio::sync::RwLock;

use crate::auth::{Claims, extract_bearer_token, validate_jwt};

use super::StoredContext;
use super::session::GatewaySession;

/// Configuration for a downstream MCP server.
#[derive(Clone)]
pub(crate) struct DownstreamServerConfig {
    /// URL of the downstream MCP server.
    pub url: String,
    /// Claims required to access this server's tools.
    pub required_claims: Vec<String>,
}

/// Shared gateway configuration.
#[derive(Clone)]
pub(crate) struct GatewayConfig {
    /// Configuration for downstream MCP servers.
    pub servers: Arc<HashMap<String, DownstreamServerConfig>>,
    /// JWT signing secret.
    pub jwt_secret: Arc<str>,
}

/// MCP Gateway that aggregates tools from multiple downstream servers.
///
/// Each gateway instance is created per MCP session. The auth context is
/// extracted from the HTTP request during initialization.
pub(crate) struct McpGateway {
    config: GatewayConfig,
    session: Arc<RwLock<Option<GatewaySession>>>,
}

impl McpGateway {
    /// Creates a new gateway with the given configuration.
    pub fn new(config: GatewayConfig) -> Self {
        Self {
            config,
            session: Arc::new(RwLock::new(None)),
        }
    }

    /// Creates a factory function for use with `StreamableHttpService`.
    pub fn factory(
        config: GatewayConfig,
    ) -> impl Fn() -> Result<Self, std::io::Error> + Clone + Send + Sync + 'static {
        move || Ok(Self::new(config.clone()))
    }

    /// Extracts auth context from HTTP request parts.
    ///
    /// Returns an error if a JWT is provided but invalid (fail fast).
    /// Returns anonymous claims if no Authorization header is present.
    fn extract_auth(&self, parts: Option<&Parts>) -> Result<(Option<String>, Claims), McpError> {
        let Some(parts) = parts else {
            log::debug!("no HTTP request parts available, using anonymous auth");
            return Ok((None, Claims::anonymous()));
        };

        let Some(auth_header) = parts
            .headers
            .get(http::header::AUTHORIZATION)
            .and_then(|h| h.to_str().ok())
            .map(String::from)
        else {
            log::debug!("no Authorization header present, using anonymous auth");
            return Ok((None, Claims::anonymous()));
        };

        // JWT provided - validate it strictly
        let token = extract_bearer_token(&auth_header).map_err(|e| {
            log::warn!("failed to extract bearer token: {e}");
            McpError::invalid_request(format!("invalid Authorization header: {e}"), None)
        })?;

        let claims = validate_jwt(token, &self.config.jwt_secret).map_err(|e| {
            log::warn!("JWT validation failed: {e}");
            McpError::invalid_request(format!("invalid JWT: {e}"), None)
        })?;

        Ok((Some(auth_header), claims))
    }

    #[traced("mcp.gateway.initialize", kind: SpanKind::Server)]
    async fn initialize_impl(
        &self,
        request: rmcp::model::InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, McpError> {
        // Store peer info
        if context.peer.peer_info().is_none() {
            context.peer.set_peer_info(request);
        }

        // Extract auth context from HTTP request (fails fast on invalid JWT)
        let parts = context.extensions.get::<Parts>();
        let (auth_header, claims) = self.extract_auth(parts)?;

        span_attr!(
            "user.subject" = claims.sub,
            "user.claims_count" = claims.claims.len() as i64
        );

        log::info!(
            "gateway session initialized: subject={}, claims={:?}",
            claims.sub,
            claims.claims
        );

        // Create session with auth context and upstream peer for notification forwarding
        let gateway_session = GatewaySession::new(
            auth_header,
            claims,
            self.config.servers.clone(),
            context.peer.clone(),
        );

        *self.session.write().await = Some(gateway_session);

        Ok(self.get_info())
    }

    #[traced("mcp.gateway.list_tools", kind: SpanKind::Server)]
    async fn list_tools_impl(&self) -> Result<ListToolsResult, McpError> {
        let mut session_guard = self.session.write().await;
        let session = session_guard
            .as_mut()
            .ok_or_else(|| McpError::internal_error("session not initialized", None))?;

        let tools = session.list_tools().await;
        span_attr!("tools.count" = tools.len() as i64);
        Ok(ListToolsResult::with_all_items(tools))
    }

    #[traced("mcp.gateway.call_tool", kind: SpanKind::Server, "tool.qualified_name" = request.name.as_ref())]
    async fn call_tool_impl(
        &self,
        request: CallToolRequestParams,
    ) -> Result<CallToolResult, McpError> {
        // Parse tool name to get server and actual tool name
        let (server_name, tool_name) = request.name.split_once('/').ok_or_else(|| {
            McpError::invalid_params(
                format!(
                    "invalid tool name format: {}, expected 'server/tool'",
                    request.name
                ),
                None,
            )
        })?;

        span_attr!("mcp.server" = server_name, "tool.name" = tool_name);

        let mut session_guard = self.session.write().await;
        let session = session_guard
            .as_mut()
            .ok_or_else(|| McpError::internal_error("session not initialized", None))?;

        session
            .call_tool(server_name, tool_name, request.arguments)
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))
    }
}

impl ServerHandler for McpGateway {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_tool_list_changed()
                .build(),
        )
        .with_protocol_version(ProtocolVersion::V_2024_11_05)
        .with_server_info(
            Implementation::new("mcp-gateway", env!("CARGO_PKG_VERSION"))
                .with_title("MCP Gateway"),
        )
        .with_instructions(
            "MCP Gateway that aggregates tools from multiple downstream servers based on your permissions.",
        )
    }

    // The gateway builds each user's session during `initialize`, so it only
    // supports protocol versions that have that handshake.
    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(ProtocolVersion::known_up_to(
            &ProtocolVersion::LATEST_WITH_INITIALIZE,
        ))
    }

    // Declining discovery tells clients that try the sessionless protocol
    // first to fall back to `initialize`.
    async fn discover(
        &self,
        _context: RequestContext<RoleServer>,
    ) -> Result<DiscoverResult, McpError> {
        Err(McpError::method_not_found::<DiscoverRequestMethod>())
    }

    async fn initialize(
        &self,
        request: rmcp::model::InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, McpError> {
        // Restore trace context from HTTP Parts extensions (not rmcp's RequestContext.extensions)
        let cx = context
            .extensions
            .get::<Parts>()
            .and_then(|parts| parts.extensions.get::<StoredContext>())
            .map(|c| c.context().clone())
            .unwrap_or_default();
        self.initialize_impl(request, context)
            .with_context(cx)
            .await
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        let cx = context
            .extensions
            .get::<Parts>()
            .and_then(|parts| parts.extensions.get::<StoredContext>())
            .map(|c| c.context().clone())
            .unwrap_or_default();
        self.list_tools_impl().with_context(cx).await
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        let cx = context
            .extensions
            .get::<Parts>()
            .and_then(|parts| parts.extensions.get::<StoredContext>())
            .map(|c| c.context().clone())
            .unwrap_or_default();
        self.call_tool_impl(request)
            .with_context(cx)
            .await
            .map(CallToolResponse::from)
    }
}
