//! Calculator MCP server.
//!
//! A simple MCP server providing basic arithmetic operations.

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

/// Request parameters for the add tool.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(crate) struct AddRequest {
    /// First number
    a: i32,
    /// Second number
    b: i32,
}

/// Request parameters for the multiply tool.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(crate) struct MultiplyRequest {
    /// First number
    a: i32,
    /// Second number
    b: i32,
}

/// Calculator MCP server providing basic arithmetic operations.
#[derive(Debug, Clone)]
pub(crate) struct CalculatorServer {
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl CalculatorServer {
    pub fn new() -> Self {
        Self {
            tool_router: Self::tool_router(),
        }
    }

    /// Add two numbers together.
    #[tool(description = "Add two numbers and return the sum.")]
    async fn add(
        &self,
        Parameters(request): Parameters<AddRequest>,
    ) -> Result<CallToolResult, McpError> {
        let result = request.a + request.b;
        Ok(CallToolResult::success(vec![Content::text(
            result.to_string(),
        )]))
    }

    /// Multiply two numbers.
    #[tool(description = "Multiply two numbers and return the product.")]
    async fn multiply(
        &self,
        Parameters(request): Parameters<MultiplyRequest>,
    ) -> Result<CallToolResult, McpError> {
        let result = request.a * request.b;
        Ok(CallToolResult::success(vec![Content::text(
            result.to_string(),
        )]))
    }
}

impl Default for CalculatorServer {
    fn default() -> Self {
        Self::new()
    }
}

#[tool_handler]
impl ServerHandler for CalculatorServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo {
            protocol_version: ProtocolVersion::V_2024_11_05,
            capabilities: ServerCapabilities::builder().enable_tools().build(),
            server_info: Implementation {
                name: "calculator".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                title: None,
                icons: None,
                website_url: None,
            },
            instructions: Some(
                "Calculator server providing basic arithmetic operations: add and multiply."
                    .to_string(),
            ),
        }
    }
}
