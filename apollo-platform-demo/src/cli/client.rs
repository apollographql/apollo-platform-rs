//! MCP client command for testing the server with trace propagation.

use std::path::PathBuf;

use apollo_opentelemetry::tower::ServiceBuilderExt;
use apollo_opentelemetry::{Telemetry, default_instrumentation_scope};
use clap::Args;
use miette::{IntoDiagnostic, Result};
use opentelemetry::trace::{SpanBuilder, SpanKind};
use opentelemetry_sdk::Resource;
use rmcp::model::{CallToolRequestParam, ClientInfo, Implementation, ProtocolVersion};
use rmcp::service::ServiceExt;
use rmcp::transport::streamable_http_client::{
    StreamableHttpClientTransport, StreamableHttpClientTransportConfig,
};
use tower::ServiceBuilder;
use tower_reqwest::HttpClientLayer;

use crate::config::Config;
use crate::mcp::TowerHttpClient;

#[derive(Args)]
pub(crate) struct ClientArgs {
    /// Path to configuration file
    #[arg(short, long, default_value = "config.yaml")]
    config: PathBuf,

    /// Server URL to connect to (overrides config)
    #[arg(short, long)]
    url: Option<String>,

    /// Tool to call (format: server/tool, e.g., weather/get_weather)
    #[arg(short, long)]
    tool: Option<String>,

    /// Tool arguments as JSON
    #[arg(short, long, default_value = "{}")]
    args: String,
}

impl ClientArgs {
    pub async fn run(self) -> Result<()> {
        let config = Config::load(&self.config)?;

        // Initialize telemetry with a different service name to distinguish from server
        let telemetry = Telemetry::builder(config.telemetry.clone())
            .with_resource_builder(Resource::builder().with_service_name("mcp-client-demo"))
            .with_log_bridge()
            .build()?;

        log::info!("=== MCP Client Demo ===");

        let url = self
            .url
            .unwrap_or_else(|| format!("http://{}/mcp", config.socket_addr().unwrap()));

        log::info!("Connecting to MCP server at {url}");

        // Create HTTP client with trace propagation
        let http_service = ServiceBuilder::new()
            .traced(
                default_instrumentation_scope!(),
                |req: &http::Request<reqwest::Body>| {
                    SpanBuilder::from_name("http.client")
                        .with_kind(SpanKind::Client)
                        .with_attributes([
                            opentelemetry::KeyValue::new(
                                "http.request.method",
                                req.method().as_str().to_owned(),
                            ),
                            opentelemetry::KeyValue::new("url.full", req.uri().to_string()),
                        ])
                },
            )
            .record_result()
            .http_client_propagation(telemetry.propagator())
            .layer(HttpClientLayer)
            .service(reqwest::Client::new());

        let tower_client = TowerHttpClient::new(http_service);

        let transport = StreamableHttpClientTransport::with_client(
            tower_client,
            StreamableHttpClientTransportConfig {
                uri: url.clone().into(),
                ..Default::default()
            },
        );

        // Create client info - this implements ClientHandler
        let client_info = ClientInfo {
            protocol_version: ProtocolVersion::V_2024_11_05,
            capabilities: Default::default(),
            client_info: Implementation {
                name: "demo-client".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                ..Default::default()
            },
        };

        // Connect to the server (initialization happens automatically)
        let client = client_info
            .serve(transport)
            .await
            .map_err(|e| miette::miette!("Failed to connect to server: {e}"))?;

        // Get server info from the peer
        if let Some(server_info) = client.peer_info() {
            log::info!(
                "Connected to: {} v{}",
                server_info.server_info.name,
                server_info.server_info.version
            );
        } else {
            log::info!("Connected to server");
        }

        // List available tools
        log::info!("\n=== Available Tools ===");
        let tools = client
            .list_tools(Default::default())
            .await
            .into_diagnostic()?;

        for tool in &tools.tools {
            log::info!(
                "  {} - {}",
                tool.name,
                tool.description.as_deref().unwrap_or("(no description)")
            );
        }

        // Call a tool if specified
        if let Some(tool_name) = self.tool {
            log::info!("\n=== Calling Tool: {} ===", tool_name);

            let arguments: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(&self.args).into_diagnostic()?;

            let result = client
                .call_tool(CallToolRequestParam {
                    name: tool_name.clone().into(),
                    arguments: Some(arguments),
                    task: None,
                })
                .await
                .into_diagnostic()?;

            for content in &result.content {
                if let Some(text) = content.raw.as_text() {
                    println!("{}", text.text);
                }
            }
        }

        client.cancel().await.into_diagnostic()?;

        log::info!("\n=== Done ===");
        Ok(())
    }
}
