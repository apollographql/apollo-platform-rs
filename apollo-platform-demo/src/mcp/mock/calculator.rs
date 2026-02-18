//! Calculator MCP server.
//!
//! A simple MCP server providing basic arithmetic operations.

use apollo_opentelemetry::traced;
use http::request::Parts;
use opentelemetry::trace::FutureExt as _;
use rmcp::{
    RoleServer, ServerHandler,
    handler::server::{router::tool::ToolRouter, tool::ToolCallContext, wrapper::Parameters},
    model::{
        CallToolRequestParam, CallToolResult, Content, ErrorData as McpError, Implementation,
        ListToolsResult, PaginatedRequestParam, ProtocolVersion, ServerCapabilities, ServerInfo,
    },
    schemars,
    service::RequestContext,
    tool, tool_router,
};
use serde::Deserialize;

use crate::mcp::StoredContext;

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
    // @readme:traced-fn
    #[traced("mcp.tool", "tool.name" = "add", "tool.param.a" = request.a as i64, "tool.param.b" = request.b as i64)]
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
    #[traced("mcp.tool", "tool.name" = "multiply", "tool.param.a" = request.a as i64, "tool.param.b" = request.b as i64)]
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

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParam>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult::with_all_items(self.tool_router.list_all()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParam,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, McpError> {
        // Restore trace context from HTTP Parts extensions (rmcp spawns tasks which breaks context)
        let cx = context
            .extensions
            .get::<Parts>()
            .and_then(|parts| parts.extensions.get::<StoredContext>())
            .map(|c| c.context().clone())
            .unwrap_or_default();

        let tcc = ToolCallContext::new(self, request, context);
        self.tool_router.call(tcc).with_context(cx).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_opentelemetry_test::{TelemetryContext, assert_span, assert_spans_snapshot};

    /// Helper to extract text content from CallToolResult.
    fn get_text_content(result: &CallToolResult) -> &str {
        result
            .content
            .first()
            .and_then(|c| c.raw.as_text())
            .map(|t| t.text.as_str())
            .expect("Expected text content")
    }

    /// Demonstrates TelemetryContext for isolated span capture in tests.
    ///
    /// Each TelemetryContext captures spans only from its thread, ensuring
    /// tests running concurrently are isolated from each other.
    #[tokio::test]
    async fn test_add_creates_span_with_attributes() {
        let ctx = TelemetryContext::new(); // @readme:telemetry-context
        let calculator = CalculatorServer::new();

        let result = calculator
            .add(Parameters(AddRequest { a: 5, b: 3 }))
            .await
            .unwrap();
        assert_eq!(get_text_content(&result), "8");

        // Use assert_span! for type-safe attribute matching
        assert_span!(ctx, "mcp.tool", "tool.name" = "add"); // @readme:assert-span
    }

    /// Demonstrates assert_spans_snapshot! for inline YAML snapshot testing.
    ///
    /// This captures all spans and compares against an inline snapshot.
    /// Run with `cargo insta test` to update snapshots.
    #[tokio::test]
    async fn test_add_span_snapshot() {
        let ctx = TelemetryContext::new();
        let calculator = CalculatorServer::new();

        let _ = calculator.add(Parameters(AddRequest { a: 5, b: 3 })).await;

        // @readme:assert-spans-snapshot
        assert_spans_snapshot!(ctx, @r#"
        - name: mcp.tool
          span_kind: Internal
          is_sampled: true
          attributes:
            tool.name: add
            tool.param.a: "5"
            tool.param.b: "3"
          status: Ok
        "#);
    }

    /// Demonstrates multiple span assertions.
    #[tokio::test]
    async fn test_multiply_creates_span() {
        let ctx = TelemetryContext::new();
        let calculator = CalculatorServer::new();

        let result = calculator
            .multiply(Parameters(MultiplyRequest { a: 4, b: 7 }))
            .await
            .unwrap();
        assert_eq!(get_text_content(&result), "28");

        assert_span!(ctx, "mcp.tool", "tool.name" = "multiply");
        assert_spans_snapshot!(ctx, @r#"
        - name: mcp.tool
          span_kind: Internal
          is_sampled: true
          attributes:
            tool.name: multiply
            tool.param.a: "4"
            tool.param.b: "7"
          status: Ok
        "#);
    }

    /// Demonstrates multiple operations creating multiple spans.
    #[tokio::test]
    async fn test_multiple_operations_create_multiple_spans() {
        let ctx = TelemetryContext::new();
        let calculator = CalculatorServer::new();

        let _ = calculator.add(Parameters(AddRequest { a: 1, b: 2 })).await;
        let _ = calculator
            .multiply(Parameters(MultiplyRequest { a: 3, b: 4 }))
            .await;

        // Both operations create separate spans
        assert_spans_snapshot!(ctx, @r#"
        - name: mcp.tool
          span_kind: Internal
          is_sampled: true
          attributes:
            tool.name: add
            tool.param.a: "1"
            tool.param.b: "2"
          status: Ok
        - name: mcp.tool
          span_kind: Internal
          is_sampled: true
          attributes:
            tool.name: multiply
            tool.param.a: "3"
            tool.param.b: "4"
          status: Ok
        "#);
    }
}
