//! MCP (Model Context Protocol) server implementation.
//!
//! This module demonstrates how to implement an MCP server using the `rmcp` crate. Key patterns:
//!
//! - **`#[tool_router]`** - Generates a router that dispatches tool calls to handler methods.
//! - **`#[tool(...)]`** - Marks a method as an MCP tool with a description for the client.
//! - **`#[tool_handler]`** - Implements the `ServerHandler` trait, wiring up the tool router.
//! - **`Parameters<T>`** - Wrapper that deserializes and validates tool arguments from JSON.
//!
//! The server exposes tools that AI assistants can call to discover Apollo platform crates
//! and integration guides.

mod crates;
mod guides;

use rmcp::{
    ServerHandler,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{
        CallToolResult, Content, ErrorData as McpError, Implementation, ProtocolVersion,
        ServerCapabilities, ServerInfo,
    },
    schemars, tool, tool_handler, tool_router,
};
use serde::Deserialize;

use crate::mcp::guides::GuideSummary;

/// Request parameters for the list_guides tool.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ListGuidesRequest {}

/// Request parameters for the get_guide tool.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct GetGuideRequest {
    /// Guide ID to fetch (e.g., "error-handling").
    #[serde(default)]
    id: Option<String>,
    /// Search term to find relevant guides (e.g., "add caching").
    #[serde(default)]
    search: Option<String>,
}

/// Request parameters for the get_crate_info tool.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct GetCrateInfoRequest {
    /// Name of the crate (e.g., "apollo-errors", "apollo-configuration").
    name: String,
}

/// Apollo Platform integration guide MCP server.
#[derive(Debug, Clone)]
pub struct ApolloPlatformServer {
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl ApolloPlatformServer {
    /// Create a new server instance.
    pub fn new() -> Self {
        Self {
            tool_router: Self::tool_router(),
        }
    }

    /// List all available integration guides.
    #[tool(
        description = "List all available Apollo platform integration guides. Use this to discover what guides are available before fetching a specific guide."
    )]
    async fn list_guides(
        &self,
        Parameters(_request): Parameters<ListGuidesRequest>,
    ) -> Result<CallToolResult, McpError> {
        let summaries: Vec<GuideSummary> = guides::all_guides()
            .iter()
            .map(GuideSummary::from)
            .collect();

        let json = serde_json::to_string_pretty(&summaries)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;

        Ok(CallToolResult::success(vec![Content::text(json)]))
    }

    /// Get a specific integration guide by ID or search for guides by task.
    #[tool(
        description = "Get an integration guide for Apollo platform crates. Provide either an 'id' to fetch a specific guide, or 'search' to find guides matching a task (e.g., 'add error handling', 'setup caching'). Returns questions to ask the user, installation instructions, best practices, and code examples."
    )]
    async fn get_guide(
        &self,
        Parameters(request): Parameters<GetGuideRequest>,
    ) -> Result<CallToolResult, McpError> {
        // If ID provided, fetch that specific guide
        if let Some(id) = request.id {
            let guide = guides::get_guide_by_id(&id)
                .ok_or_else(|| McpError::invalid_params(format!("unknown guide: {id}"), None))?;

            let json = serde_json::to_string_pretty(&guide)
                .map_err(|e| McpError::internal_error(e.to_string(), None))?;

            return Ok(CallToolResult::success(vec![Content::text(json)]));
        }

        // If search provided, search for matching guides
        if let Some(search) = request.search {
            let results = guides::search_guides(&search);

            if results.is_empty() {
                return Err(McpError::invalid_params(
                    format!("no guides found matching: {search}"),
                    None,
                ));
            }

            // If only one result, return the full guide
            if results.len() == 1 {
                let json = serde_json::to_string_pretty(&results[0])
                    .map_err(|e| McpError::internal_error(e.to_string(), None))?;
                return Ok(CallToolResult::success(vec![Content::text(json)]));
            }

            // Multiple results, return summaries
            let summaries: Vec<GuideSummary> = results.iter().map(GuideSummary::from).collect();
            let json = serde_json::to_string_pretty(&summaries)
                .map_err(|e| McpError::internal_error(e.to_string(), None))?;

            return Ok(CallToolResult::success(vec![Content::text(json)]));
        }

        Err(McpError::invalid_params(
            "provide either 'id' or 'search' parameter",
            None,
        ))
    }

    /// Get detailed information about a specific crate.
    #[tool(
        description = "Get detailed information about a specific Apollo platform crate, including features, dependencies, and usage examples. Use this when you need specifics about a crate's capabilities."
    )]
    async fn get_crate_info(
        &self,
        Parameters(request): Parameters<GetCrateInfoRequest>,
    ) -> Result<CallToolResult, McpError> {
        let info = crates::get_crate(&request.name).ok_or_else(|| {
            McpError::invalid_params(format!("unknown crate: {}", request.name), None)
        })?;

        let json = serde_json::to_string_pretty(&info)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;

        Ok(CallToolResult::success(vec![Content::text(json)]))
    }
}

impl Default for ApolloPlatformServer {
    fn default() -> Self {
        Self::new()
    }
}

#[tool_handler]
impl ServerHandler for ApolloPlatformServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo {
            protocol_version: ProtocolVersion::V_2024_11_05,
            capabilities: ServerCapabilities::builder().enable_tools().build(),
            server_info: Implementation {
                name: "apollo-platform-demo".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                title: None,
                icons: None,
                website_url: None,
            },
            instructions: Some(
                "Apollo Platform integration guide server. Use list_guides to see available guides, \
                 get_guide to fetch integration instructions for a specific task, and get_crate_info \
                 for detailed crate information."
                    .to_string(),
            ),
        }
    }
}
