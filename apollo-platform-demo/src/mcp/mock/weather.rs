//! Weather MCP server.
//!
//! A mock MCP server providing weather information (returns mock data).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use apollo_opentelemetry::{span_attr, traced};
use http::request::Parts;
use opentelemetry::trace::FutureExt as _;
use rmcp::{
    Peer, RoleServer, ServerHandler,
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

/// Request parameters for the get_weather tool.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(crate) struct GetWeatherRequest {
    /// City name (e.g., "London", "New York")
    city: String,
}

/// Request parameters for the get_forecast tool.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(crate) struct GetForecastRequest {
    /// City name (e.g., "London", "New York")
    city: String,
    /// Number of days to forecast (1-7)
    days: i32,
}

/// Weather MCP server providing mock weather data.
#[derive(Debug, Clone)]
pub(crate) struct WeatherServer {
    tool_router: ToolRouter<Self>,
    /// Whether the forecast tool is enabled (can be toggled for demo)
    forecast_enabled: Arc<AtomicBool>,
}

#[tool_router]
impl WeatherServer {
    pub fn new() -> Self {
        Self::with_state(Arc::new(AtomicBool::new(true)))
    }

    /// Creates a weather server with shared forecast state.
    ///
    /// Use this when multiple server instances need to share the same toggle state,
    /// e.g., when the gateway creates ephemeral connections.
    pub fn with_state(forecast_enabled: Arc<AtomicBool>) -> Self {
        Self {
            tool_router: Self::tool_router(),
            forecast_enabled,
        }
    }

    /// Returns whether the forecast tool is currently enabled.
    pub fn is_forecast_enabled(&self) -> bool {
        self.forecast_enabled.load(Ordering::Relaxed)
    }

    /// Get current weather for a city.
    #[traced("mcp.tool", "tool.name" = "get_weather", "tool.param.city" = request.city.as_str())]
    #[tool(description = "Get the current weather conditions for a city.")]
    async fn get_weather(
        &self,
        Parameters(request): Parameters<GetWeatherRequest>,
    ) -> Result<CallToolResult, McpError> {
        // Mock weather data based on city name hash
        let temp = ((request.city.len() * 7) % 30) as i32 + 5;
        let conditions = match request.city.len() % 4 {
            0 => "sunny",
            1 => "cloudy",
            2 => "rainy",
            _ => "partly cloudy",
        };

        // @readme:span-attr
        span_attr!(
            "weather.temperature_celsius" = temp as i64,
            "weather.conditions" = conditions
        );
        let response = format!("Weather in {}: {}°C, {}", request.city, temp, conditions);
        Ok(CallToolResult::success(vec![Content::text(response)]))
    }

    /// Get weather forecast for a city.
    #[traced("mcp.tool", "tool.name" = "get_forecast", "tool.param.city" = request.city.as_str(), "tool.param.days" = request.days as i64)]
    #[tool(description = "Get a multi-day weather forecast for a city.")]
    async fn get_forecast(
        &self,
        Parameters(request): Parameters<GetForecastRequest>,
    ) -> Result<CallToolResult, McpError> {
        let days = request.days.clamp(1, 7);
        let mut forecast = format!("{}-day forecast for {}:\n", days, request.city);

        for day in 1..=days {
            let temp = ((request.city.len() * 7 + day as usize) % 30) as i32 + 5;
            let conditions = match (request.city.len() + day as usize) % 4 {
                0 => "sunny",
                1 => "cloudy",
                2 => "rainy",
                _ => "partly cloudy",
            };
            forecast.push_str(&format!("  Day {}: {}°C, {}\n", day, temp, conditions));
        }

        span_attr!("forecast.days_returned" = days as i64);
        Ok(CallToolResult::success(vec![Content::text(forecast)]))
    }

    /// Toggle the forecast tool and send a tools/list_changed notification.
    #[traced("mcp.tool", "tool.name" = "toggle_forecast")]
    #[tool(description = "Toggle the forecast tool on/off and notify clients of the change.")]
    async fn toggle_forecast(&self, peer: Peer<RoleServer>) -> Result<CallToolResult, McpError> {
        // Toggle the forecast enabled state
        let was_enabled = self.forecast_enabled.fetch_xor(true, Ordering::Relaxed);
        let is_now_enabled = !was_enabled;
        span_attr!("forecast.enabled" = is_now_enabled);

        // Notify clients that the tool list has changed
        peer.notify_tool_list_changed().await.map_err(|e| {
            McpError::internal_error(format!("failed to send notification: {}", e), None)
        })?;

        let status = if is_now_enabled {
            "enabled"
        } else {
            "disabled"
        };
        Ok(CallToolResult::success(vec![Content::text(format!(
            "Forecast tool is now {status}. Tool list changed notification sent."
        ))]))
    }
}

impl Default for WeatherServer {
    fn default() -> Self {
        Self::new()
    }
}

impl ServerHandler for WeatherServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo {
            protocol_version: ProtocolVersion::V_2024_11_05,
            capabilities: ServerCapabilities::builder()
                .enable_tools()
                .enable_tool_list_changed()
                .build(),
            server_info: Implementation {
                name: "weather".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                title: None,
                icons: None,
                website_url: None,
            },
            instructions: Some(
                "Weather server providing current conditions and forecasts for any city."
                    .to_string(),
            ),
        }
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParam>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        let mut tools = self.tool_router.list_all();

        // Filter out the forecast tool if disabled
        if !self.is_forecast_enabled() {
            tools.retain(|t| t.name != "get_forecast");
        }

        Ok(ListToolsResult::with_all_items(tools))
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
    use rmcp::handler::server::wrapper::Parameters;

    fn get_text_content(result: &CallToolResult) -> &str {
        result
            .content
            .first()
            .and_then(|c| c.raw.as_text())
            .map(|t| t.text.as_str())
            .expect("Expected text content")
    }

    #[tokio::test]
    async fn get_weather_returns_mock_data() {
        let server = WeatherServer::new();
        let result = server
            .get_weather(Parameters(GetWeatherRequest {
                city: "London".to_string(),
            }))
            .await
            .unwrap();

        let text = get_text_content(&result);
        assert!(text.contains("London"));
        assert!(text.contains("°C"));
    }

    #[tokio::test]
    async fn get_weather_creates_span_with_attributes() {
        let ctx = TelemetryContext::new();
        let server = WeatherServer::new();

        let _ = server
            .get_weather(Parameters(GetWeatherRequest {
                city: "Paris".to_string(),
            }))
            .await;

        assert_span!(ctx, "mcp.tool", "tool.name" = "get_weather");
        assert_spans_snapshot!(ctx, @r#"
        - name: mcp.tool
          span_kind: Internal
          is_sampled: true
          attributes:
            tool.name: get_weather
            tool.param.city: Paris
            weather.conditions: cloudy
            weather.temperature_celsius: "10"
          status: Ok
        "#);
    }

    #[tokio::test]
    async fn get_forecast_clamps_days_to_valid_range() {
        let server = WeatherServer::new();

        // Test days > 7 gets clamped to 7
        let result = server
            .get_forecast(Parameters(GetForecastRequest {
                city: "Tokyo".to_string(),
                days: 10,
            }))
            .await
            .unwrap();
        let text = get_text_content(&result);
        assert!(text.contains("7-day forecast"));

        // Test days < 1 gets clamped to 1
        let result = server
            .get_forecast(Parameters(GetForecastRequest {
                city: "Tokyo".to_string(),
                days: 0,
            }))
            .await
            .unwrap();
        let text = get_text_content(&result);
        assert!(text.contains("1-day forecast"));
    }

    #[tokio::test]
    async fn get_forecast_creates_span_with_attributes() {
        let ctx = TelemetryContext::new();
        let server = WeatherServer::new();

        let _ = server
            .get_forecast(Parameters(GetForecastRequest {
                city: "Berlin".to_string(),
                days: 3,
            }))
            .await;

        assert_span!(ctx, "mcp.tool", "tool.name" = "get_forecast");
        assert_spans_snapshot!(ctx, @r#"
        - name: mcp.tool
          span_kind: Internal
          is_sampled: true
          attributes:
            forecast.days_returned: "3"
            tool.name: get_forecast
            tool.param.city: Berlin
            tool.param.days: "3"
          status: Ok
        "#);
    }

    #[tokio::test]
    async fn forecast_enabled_state_is_shared() {
        let shared_state = Arc::new(AtomicBool::new(true));
        let server1 = WeatherServer::with_state(shared_state.clone());
        let server2 = WeatherServer::with_state(shared_state.clone());

        assert!(server1.is_forecast_enabled());
        assert!(server2.is_forecast_enabled());

        // Disable via the shared state
        shared_state.store(false, Ordering::Relaxed);

        assert!(!server1.is_forecast_enabled());
        assert!(!server2.is_forecast_enabled());
    }
}
