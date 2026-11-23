//! Integration tests for the MCP gateway.
//!
//! Tests JWT authentication, claim-based authorization, tool routing, and notification forwarding.

use std::sync::atomic::AtomicBool;
use std::{collections::HashMap, net::SocketAddr, sync::Arc};

use jsonwebtoken::{EncodingKey, Header, encode};
use rmcp::transport::streamable_http_client::{
    StreamableHttpClientTransport, StreamableHttpClientTransportConfig,
};
use rmcp::transport::streamable_http_server::{
    StreamableHttpService, session::local::LocalSessionManager,
};
use rmcp::{
    ClientHandler, RoleClient,
    model::{CallToolRequestParams, ProtocolVersion},
    service::{
        ClientInitializeError, ClientLifecycleMode, ClientServiceExt, NotificationContext,
        ServiceExt,
    },
};
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;
use tokio::sync::Notify;

use super::{CalculatorServer, DownstreamServerConfig, GatewayConfig, McpGateway, WeatherServer};

const JWT_SECRET: &str = "test-secret-key";

/// JWT claims for testing.
#[derive(Debug, Serialize, Deserialize)]
struct TestClaims {
    sub: String,
    exp: u64,
    claims: Vec<String>,
}

/// Creates a JWT token with the given claims.
fn create_jwt(claims: &[&str]) -> String {
    let test_claims = TestClaims {
        sub: "test-user".to_string(),
        exp: u64::MAX,
        claims: claims.iter().map(|s| s.to_string()).collect(),
    };
    encode(
        &Header::default(),
        &test_claims,
        &EncodingKey::from_secret(JWT_SECRET.as_bytes()).unwrap(),
    )
    .unwrap()
}

fn json_args(value: serde_json::Value) -> Option<serde_json::Map<String, serde_json::Value>> {
    value.as_object().cloned()
}

fn create_transport(
    url: &str,
    auth_token: Option<&str>,
) -> StreamableHttpClientTransport<reqwest::Client> {
    let mut config = StreamableHttpClientTransportConfig::with_uri(url);
    if let Some(token) = auth_token {
        config = config.auth_header(token);
    }
    StreamableHttpClientTransport::from_config(config)
}

/// Test server that runs the gateway with mock downstream servers.
struct TestServer {
    addr: SocketAddr,
    shutdown_tx: tokio::sync::oneshot::Sender<()>,
}

impl TestServer {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();

        // Create mock MCP services
        let calculator_service = StreamableHttpService::new(
            || Ok(CalculatorServer::new()),
            LocalSessionManager::default().into(),
            Default::default(),
        );

        // Share forecast state across all WeatherServer instances so toggle works
        // across ephemeral connections
        let forecast_state = Arc::new(AtomicBool::new(true));
        let weather_service = StreamableHttpService::new(
            {
                let state = forecast_state.clone();
                move || Ok(WeatherServer::with_state(state.clone()))
            },
            LocalSessionManager::default().into(),
            Default::default(),
        );

        // Gateway configuration pointing to in-process mock servers
        let mut servers = HashMap::new();
        servers.insert(
            "calculator".to_string(),
            DownstreamServerConfig {
                url: format!("http://{}/mock/calculator", addr),
                required_claims: vec!["calc:use".to_string()],
            },
        );
        servers.insert(
            "weather".to_string(),
            DownstreamServerConfig {
                url: format!("http://{}/mock/weather", addr),
                required_claims: vec![],
            },
        );

        let gateway_config = GatewayConfig {
            servers: Arc::new(servers),
            jwt_secret: Arc::from(JWT_SECRET),
        };

        let gateway_service = StreamableHttpService::new(
            McpGateway::factory(gateway_config),
            LocalSessionManager::default().into(),
            Default::default(),
        );

        let app = axum::Router::new()
            .nest_service("/mock/calculator", calculator_service)
            .nest_service("/mock/weather", weather_service)
            .nest_service("/mcp", gateway_service);

        tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = shutdown_rx.await;
                })
                .await
                .unwrap();
        });

        // Give the server a moment to start
        tokio::time::sleep(tokio::time::Duration::from_millis(10)).await;

        Self { addr, shutdown_tx }
    }

    fn gateway_url(&self) -> String {
        format!("http://{}/mcp", self.addr)
    }

    fn shutdown(self) {
        let _ = self.shutdown_tx.send(());
    }
}

// =============================================================================
// Access Control Tests
// =============================================================================

#[tokio::test]
async fn anonymous_access_lists_only_public_tools() {
    let server = TestServer::start().await;

    let transport = create_transport(&server.gateway_url(), None);
    let mcp_client = ().serve(transport).await.expect("failed to connect");

    let tools = mcp_client
        .list_tools(Default::default())
        .await
        .expect("failed to list tools");

    let tool_names: Vec<_> = tools.tools.iter().map(|t| t.name.as_ref()).collect();

    // Should only see weather tools (public), not calculator (requires calc:use)
    assert!(
        tool_names.iter().any(|n| n.starts_with("weather/")),
        "should have weather tools, got: {:?}",
        tool_names
    );
    assert!(
        !tool_names.iter().any(|n| n.starts_with("calculator/")),
        "should not have calculator tools without auth, got: {:?}",
        tool_names
    );

    let _ = mcp_client.cancel().await;
    server.shutdown();
}

#[tokio::test]
async fn authenticated_access_lists_all_authorized_tools() {
    let server = TestServer::start().await;
    let token = create_jwt(&["calc:use"]);

    let transport = create_transport(&server.gateway_url(), Some(&token));
    let mcp_client = ().serve(transport).await.expect("failed to connect");

    let tools = mcp_client
        .list_tools(Default::default())
        .await
        .expect("failed to list tools");

    let tool_names: Vec<_> = tools.tools.iter().map(|t| t.name.as_ref()).collect();

    // Should see both calculator and weather tools
    assert!(
        tool_names.iter().any(|n| n.starts_with("weather/")),
        "should have weather tools, got: {:?}",
        tool_names
    );
    assert!(
        tool_names.iter().any(|n| n.starts_with("calculator/")),
        "should have calculator tools with calc:use claim, got: {:?}",
        tool_names
    );

    // Verify specific tools exist with correct prefixes
    assert!(
        tool_names.contains(&"calculator/add"),
        "missing calculator/add"
    );
    assert!(
        tool_names.contains(&"calculator/multiply"),
        "missing calculator/multiply"
    );
    assert!(
        tool_names.contains(&"weather/get_weather"),
        "missing weather/get_weather"
    );
    assert!(
        tool_names.contains(&"weather/get_forecast"),
        "missing weather/get_forecast"
    );
    assert!(
        tool_names.contains(&"weather/toggle_forecast"),
        "missing weather/toggle_forecast"
    );

    let _ = mcp_client.cancel().await;
    server.shutdown();
}

#[tokio::test]
async fn anonymous_denied_access_to_protected_server() {
    let server = TestServer::start().await;

    let transport = create_transport(&server.gateway_url(), None);
    let mcp_client = ().serve(transport).await.expect("failed to connect");

    // Anonymous users cannot call calculator tools
    let result = mcp_client
        .call_tool(
            CallToolRequestParams::new("calculator/add")
                .with_arguments(json_args(serde_json::json!({"a": 5, "b": 3})).unwrap()),
        )
        .await;

    assert!(
        result.is_err(),
        "should deny anonymous access to calculator"
    );

    let _ = mcp_client.cancel().await;
    server.shutdown();
}

#[tokio::test]
async fn public_tool_callable_without_auth() {
    let server = TestServer::start().await;

    let transport = create_transport(&server.gateway_url(), None);
    let mcp_client = ().serve(transport).await.expect("failed to connect");

    // Anonymous users can call weather tools (public server)
    let result = mcp_client
        .call_tool(
            CallToolRequestParams::new("weather/get_weather")
                .with_arguments(json_args(serde_json::json!({"city": "London"})).unwrap()),
        )
        .await
        .expect("failed to call tool");

    // Just verify it succeeded - don't test the weather formatting
    assert!(!result.content.is_empty(), "should return content");

    let _ = mcp_client.cancel().await;
    server.shutdown();
}

#[tokio::test]
async fn protected_tool_callable_with_auth() {
    let server = TestServer::start().await;
    let token = create_jwt(&["calc:use"]);

    let transport = create_transport(&server.gateway_url(), Some(&token));
    let mcp_client = ().serve(transport).await.expect("failed to connect");

    let result = mcp_client
        .call_tool(
            CallToolRequestParams::new("calculator/add")
                .with_arguments(json_args(serde_json::json!({"a": 5, "b": 3})).unwrap()),
        )
        .await
        .expect("failed to call tool");

    // Just verify it succeeded - don't test the arithmetic
    assert!(!result.content.is_empty(), "should return content");

    let _ = mcp_client.cancel().await;
    server.shutdown();
}

// =============================================================================
// Tool Routing Tests
// =============================================================================

#[tokio::test]
async fn tool_descriptions_include_server_prefix() {
    let server = TestServer::start().await;
    let token = create_jwt(&["calc:use"]);

    let transport = create_transport(&server.gateway_url(), Some(&token));
    let mcp_client = ().serve(transport).await.expect("failed to connect");

    let tools = mcp_client
        .list_tools(Default::default())
        .await
        .expect("failed to list tools");

    // Find the add tool and check its description
    let add_tool = tools
        .tools
        .iter()
        .find(|t| t.name.as_ref() == "calculator/add");
    assert!(add_tool.is_some(), "should find calculator/add tool");

    let description = add_tool.unwrap().description.as_ref().unwrap();
    assert!(
        description.starts_with("[calculator]"),
        "description should be prefixed with server name, got: {}",
        description
    );

    let _ = mcp_client.cancel().await;
    server.shutdown();
}

#[tokio::test]
async fn invalid_tool_format_rejected() {
    let server = TestServer::start().await;
    let token = create_jwt(&["calc:use"]);

    let transport = create_transport(&server.gateway_url(), Some(&token));
    let mcp_client = ().serve(transport).await.expect("failed to connect");

    // Try to call a tool without server prefix - should fail
    let result = mcp_client
        .call_tool(
            CallToolRequestParams::new("add") // Missing "calculator/" prefix
                .with_arguments(json_args(serde_json::json!({"a": 1, "b": 2})).unwrap()),
        )
        .await;

    assert!(result.is_err(), "should fail without server/tool format");

    let _ = mcp_client.cancel().await;
    server.shutdown();
}

#[tokio::test]
async fn unknown_server_rejected() {
    let server = TestServer::start().await;
    let token = create_jwt(&["calc:use"]);

    let transport = create_transport(&server.gateway_url(), Some(&token));
    let mcp_client = ().serve(transport).await.expect("failed to connect");

    let result = mcp_client
        .call_tool(CallToolRequestParams::new("unknown_server/some_tool"))
        .await;

    assert!(result.is_err(), "should fail for unknown server");

    let _ = mcp_client.cancel().await;
    server.shutdown();
}

// =============================================================================
// Protocol Version Tests
// =============================================================================

#[tokio::test]
async fn client_preferring_sessionless_protocol_falls_back_to_initialize() {
    let server = TestServer::start().await;

    let transport = create_transport(&server.gateway_url(), None);
    let mcp_client = ()
        .serve_with_lifecycle(
            transport,
            ClientLifecycleMode::Auto {
                preferred_versions: vec![
                    ProtocolVersion::V_2026_07_28,
                    ProtocolVersion::V_2025_11_25,
                ],
                legacy_version: None,
            },
        )
        .await
        .expect("failed to connect");

    let server_info = mcp_client.peer_info().expect("missing server info");
    assert_eq!(server_info.protocol_version, ProtocolVersion::V_2024_11_05);

    let tools = mcp_client
        .list_tools(Default::default())
        .await
        .expect("failed to list tools");
    assert!(
        tools.tools.iter().any(|t| t.name.starts_with("weather/")),
        "should have weather tools, got: {:?}",
        tools.tools
    );

    let _ = mcp_client.cancel().await;
    server.shutdown();
}

#[tokio::test]
async fn client_offering_only_sessionless_protocol_is_rejected() {
    let server = TestServer::start().await;

    let transport = create_transport(&server.gateway_url(), None);
    let result = ()
        .serve_with_lifecycle(
            transport,
            ClientLifecycleMode::Discover {
                preferred_versions: vec![ProtocolVersion::V_2026_07_28],
            },
        )
        .await;

    match result {
        Err(ClientInitializeError::NoCompatibleProtocolVersion {
            server_supported, ..
        }) => assert!(
            !server_supported.contains(&ProtocolVersion::V_2026_07_28),
            "gateway should not offer 2026-07-28, got: {server_supported:?}"
        ),
        Err(other) => panic!("expected no compatible protocol version, got: {other}"),
        Ok(_) => panic!("expected the connection to be rejected"),
    }

    server.shutdown();
}

// =============================================================================
// Notification Tests
// =============================================================================

/// A client handler that tracks when it receives tool list changed notifications.
struct NotificationTracker {
    tool_list_changed: Arc<Notify>,
}

impl ClientHandler for NotificationTracker {
    async fn on_tool_list_changed(&self, _context: NotificationContext<RoleClient>) {
        self.tool_list_changed.notify_one();
    }
}

#[tokio::test]
async fn forwards_tool_list_changed_notification() {
    let server = TestServer::start().await;

    let tool_list_changed = Arc::new(Notify::new());
    let tracker = NotificationTracker {
        tool_list_changed: tool_list_changed.clone(),
    };

    let transport = create_transport(&server.gateway_url(), None);
    let mcp_client = tracker.serve(transport).await.expect("failed to connect");

    // Register interest in the notification BEFORE triggering it to avoid race condition
    let notified = tool_list_changed.notified();

    // Toggle the forecast tool, which sends a notification
    let result = mcp_client
        .call_tool(CallToolRequestParams::new("weather/toggle_forecast"))
        .await
        .expect("failed to call toggle_forecast");

    let text = result.content[0].as_text().expect("expected text content");

    assert!(text.text.contains("notification sent"));

    // Wait for the notification to be forwarded (with timeout)
    let notification_received =
        tokio::time::timeout(tokio::time::Duration::from_secs(5), notified).await;

    assert!(
        notification_received.is_ok(),
        "should receive tool list changed notification within 5 seconds"
    );

    let _ = mcp_client.cancel().await;
    server.shutdown();
}

#[tokio::test]
async fn toggle_forecast_available_in_tool_list() {
    let server = TestServer::start().await;

    let transport = create_transport(&server.gateway_url(), None);
    let mcp_client = ().serve(transport).await.expect("failed to connect");

    let tools = mcp_client
        .list_tools(Default::default())
        .await
        .expect("failed to list tools");

    let tool_names: Vec<_> = tools.tools.iter().map(|t| t.name.as_ref()).collect();

    // The toggle_forecast tool should be visible since weather is public
    assert!(
        tool_names.contains(&"weather/toggle_forecast"),
        "should have weather/toggle_forecast tool, got: {:?}",
        tool_names
    );

    let _ = mcp_client.cancel().await;
    server.shutdown();
}

#[tokio::test]
async fn toggle_forecast_removes_and_adds_tool() {
    let server = TestServer::start().await;

    let transport = create_transport(&server.gateway_url(), None);
    let mcp_client = ().serve(transport).await.expect("failed to connect");

    // Initially, get_forecast should be available
    let tools = mcp_client
        .list_tools(Default::default())
        .await
        .expect("failed to list tools");
    let tool_names: Vec<_> = tools.tools.iter().map(|t| t.name.as_ref()).collect();
    assert!(
        tool_names.contains(&"weather/get_forecast"),
        "get_forecast should be available initially"
    );

    // Toggle forecast off
    let result = mcp_client
        .call_tool(CallToolRequestParams::new("weather/toggle_forecast"))
        .await
        .expect("failed to toggle forecast");

    let text = result.content[0].as_text().expect("expected text content");
    assert!(text.text.contains("disabled"), "should report disabled");

    // Now get_forecast should be gone
    let tools = mcp_client
        .list_tools(Default::default())
        .await
        .expect("failed to list tools");
    let tool_names: Vec<_> = tools.tools.iter().map(|t| t.name.as_ref()).collect();
    assert!(
        !tool_names.contains(&"weather/get_forecast"),
        "get_forecast should be disabled after toggle"
    );

    // Toggle forecast back on
    let result = mcp_client
        .call_tool(CallToolRequestParams::new("weather/toggle_forecast"))
        .await
        .expect("failed to toggle forecast");

    let text = result.content[0].as_text().expect("expected text content");
    assert!(text.text.contains("enabled"), "should report enabled");

    // Now get_forecast should be back
    let tools = mcp_client
        .list_tools(Default::default())
        .await
        .expect("failed to list tools");
    let tool_names: Vec<_> = tools.tools.iter().map(|t| t.name.as_ref()).collect();
    assert!(
        tool_names.contains(&"weather/get_forecast"),
        "get_forecast should be enabled after second toggle"
    );

    let _ = mcp_client.cancel().await;
    server.shutdown();
}
