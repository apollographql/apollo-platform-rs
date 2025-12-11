//! Integration tests for the MCP server using an in-process axum client.

use std::{pin::Pin, sync::Arc};

use axum::{Router, body::Body};
use futures::Stream;
use http_body_util::BodyExt;
use rmcp::{
    model::CallToolRequestParam,
    service::ServiceExt,
    transport::streamable_http_client::{
        SseError, StreamableHttpClient, StreamableHttpClientTransport,
        StreamableHttpClientTransportConfig, StreamableHttpError, StreamableHttpPostResponse,
    },
};
use sse_stream::Sse;
use tower::util::ServiceExt as TowerServiceExt;

use apollo_platform_demo::ApolloPlatformServer;

/// A test client that calls the axum service directly without HTTP.
#[derive(Clone)]
struct AxumTestClient {
    router: Router,
    base_path: Arc<str>,
}

impl AxumTestClient {
    fn new(router: Router, base_path: &str) -> Self {
        Self {
            router,
            base_path: base_path.into(),
        }
    }
}

/// Error type for the test client.
#[derive(Debug, thiserror::Error)]
enum TestClientError {
    #[error("request failed: {0}")]
    Request(String),
    #[error("body error: {0}")]
    Body(String),
}

impl StreamableHttpClient for AxumTestClient {
    type Error = TestClientError;

    fn post_message(
        &self,
        _uri: Arc<str>,
        message: rmcp::model::ClientJsonRpcMessage,
        session_id: Option<Arc<str>>,
        _auth_header: Option<String>,
    ) -> impl std::future::Future<
        Output = Result<StreamableHttpPostResponse, StreamableHttpError<Self::Error>>,
    > + Send {
        let router = self.router.clone();
        let base_path = self.base_path.clone();

        async move {
            let body = serde_json::to_vec(&message).map_err(|e| {
                StreamableHttpError::Client(TestClientError::Request(e.to_string()))
            })?;

            let mut request = http::Request::builder()
                .method(http::Method::POST)
                .uri(base_path.as_ref())
                .header("content-type", "application/json")
                .header("accept", "application/json, text/event-stream");

            if let Some(sid) = &session_id {
                request = request.header("mcp-session-id", sid.as_ref());
            }

            let request = request.body(Body::from(body)).map_err(|e| {
                StreamableHttpError::Client(TestClientError::Request(e.to_string()))
            })?;

            let response = router.oneshot(request).await.map_err(|e| {
                StreamableHttpError::Client(TestClientError::Request(e.to_string()))
            })?;

            let session_id = response
                .headers()
                .get("mcp-session-id")
                .and_then(|v| v.to_str().ok())
                .map(String::from);

            let content_type = response
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");

            if response.status() == http::StatusCode::ACCEPTED {
                return Ok(StreamableHttpPostResponse::Accepted);
            }

            if content_type.contains("text/event-stream") {
                let body_stream = response.into_body();
                let sse_stream = sse_stream::SseStream::new(body_stream);
                let mapped = futures::StreamExt::map(sse_stream, |result| {
                    result.map_err(|e| match e {
                        sse_stream::Error::Body(e) => SseError::Body(e),
                        sse_stream::Error::InvalidLine => SseError::InvalidLine,
                        sse_stream::Error::DuplicatedEventLine => SseError::DuplicatedEventLine,
                        sse_stream::Error::DuplicatedIdLine => SseError::DuplicatedIdLine,
                        sse_stream::Error::DuplicatedRetry => SseError::DuplicatedRetry,
                        sse_stream::Error::Utf8Parse(e) => SseError::Utf8Parse(e),
                        sse_stream::Error::IntParse(e) => SseError::IntParse(e),
                    })
                });
                return Ok(StreamableHttpPostResponse::Sse(
                    Box::pin(mapped),
                    session_id,
                ));
            }

            // JSON response
            let body =
                response.into_body().collect().await.map_err(|e| {
                    StreamableHttpError::Client(TestClientError::Body(e.to_string()))
                })?;

            let message: rmcp::model::ServerJsonRpcMessage =
                serde_json::from_slice(&body.to_bytes()).map_err(|e| {
                    StreamableHttpError::Client(TestClientError::Body(e.to_string()))
                })?;

            Ok(StreamableHttpPostResponse::Json(message, session_id))
        }
    }

    fn delete_session(
        &self,
        _uri: Arc<str>,
        session_id: Arc<str>,
        _auth_header: Option<String>,
    ) -> impl std::future::Future<Output = Result<(), StreamableHttpError<Self::Error>>> + Send
    {
        let router = self.router.clone();
        let base_path = self.base_path.clone();

        async move {
            let request = http::Request::builder()
                .method(http::Method::DELETE)
                .uri(base_path.as_ref())
                .header("mcp-session-id", session_id.as_ref())
                .body(Body::empty())
                .map_err(|e| {
                    StreamableHttpError::Client(TestClientError::Request(e.to_string()))
                })?;

            router.oneshot(request).await.map_err(|e| {
                StreamableHttpError::Client(TestClientError::Request(e.to_string()))
            })?;

            Ok(())
        }
    }

    fn get_stream(
        &self,
        _uri: Arc<str>,
        session_id: Arc<str>,
        _last_event_id: Option<String>,
        _auth_header: Option<String>,
    ) -> impl std::future::Future<
        Output = Result<
            Pin<Box<dyn Stream<Item = Result<Sse, SseError>> + Send>>,
            StreamableHttpError<Self::Error>,
        >,
    > + Send {
        let router = self.router.clone();
        let base_path = self.base_path.clone();

        async move {
            let request = http::Request::builder()
                .method(http::Method::GET)
                .uri(base_path.as_ref())
                .header("accept", "text/event-stream")
                .header("mcp-session-id", session_id.as_ref())
                .body(Body::empty())
                .map_err(|e| {
                    StreamableHttpError::Client(TestClientError::Request(e.to_string()))
                })?;

            let response = router.oneshot(request).await.map_err(|e| {
                StreamableHttpError::Client(TestClientError::Request(e.to_string()))
            })?;

            let body = response.into_body();
            let sse_stream = sse_stream::SseStream::new(body);
            let mapped = futures::StreamExt::map(sse_stream, |result| {
                result.map_err(|e| match e {
                    sse_stream::Error::Body(e) => SseError::Body(e),
                    sse_stream::Error::InvalidLine => SseError::InvalidLine,
                    sse_stream::Error::DuplicatedEventLine => SseError::DuplicatedEventLine,
                    sse_stream::Error::DuplicatedIdLine => SseError::DuplicatedIdLine,
                    sse_stream::Error::DuplicatedRetry => SseError::DuplicatedRetry,
                    sse_stream::Error::Utf8Parse(e) => SseError::Utf8Parse(e),
                    sse_stream::Error::IntParse(e) => SseError::IntParse(e),
                })
            });
            Ok(Box::pin(mapped) as Pin<Box<dyn Stream<Item = _> + Send>>)
        }
    }
}

/// Create the MCP service router for testing.
fn create_test_router() -> Router {
    use rmcp::transport::streamable_http_server::{
        StreamableHttpService, session::local::LocalSessionManager,
    };

    let mcp_service = StreamableHttpService::new(
        || Ok(ApolloPlatformServer::new()),
        LocalSessionManager::default().into(),
        Default::default(),
    );

    Router::new().nest_service("/mcp", mcp_service)
}

fn test_config() -> StreamableHttpClientTransportConfig {
    StreamableHttpClientTransportConfig {
        uri: "http://test/mcp".into(),
        ..Default::default()
    }
}

fn json_args(value: serde_json::Value) -> Option<serde_json::Map<String, serde_json::Value>> {
    value.as_object().cloned()
}

#[tokio::test]
async fn test_list_guides() {
    let router = create_test_router();
    let client = AxumTestClient::new(router, "/mcp");

    let transport = StreamableHttpClientTransport::with_client(client, test_config());
    let mcp_client = ().serve(transport).await.expect("failed to connect");

    let result = mcp_client
        .call_tool(CallToolRequestParam {
            name: "list_guides".into(),
            arguments: json_args(serde_json::json!({})),
        })
        .await
        .expect("failed to call tool");

    assert!(!result.content.is_empty());
    let text = result.content[0]
        .raw
        .as_text()
        .expect("expected text content");

    let guides: Vec<serde_json::Value> =
        serde_json::from_str(&text.text).expect("failed to parse JSON");
    assert!(!guides.is_empty());

    // Verify we have expected guides
    let guide_ids: Vec<&str> = guides
        .iter()
        .filter_map(|g| g.get("id").and_then(|id| id.as_str()))
        .collect();
    assert!(guide_ids.contains(&"configuration"));
    assert!(guide_ids.contains(&"error-handling"));

    let _ = mcp_client.cancel().await;
}

#[tokio::test]
async fn test_get_guide_by_id() {
    let router = create_test_router();
    let client = AxumTestClient::new(router, "/mcp");

    let transport = StreamableHttpClientTransport::with_client(client, test_config());
    let mcp_client = ().serve(transport).await.expect("failed to connect");

    let result = mcp_client
        .call_tool(CallToolRequestParam {
            name: "get_guide".into(),
            arguments: json_args(serde_json::json!({ "id": "configuration" })),
        })
        .await
        .expect("failed to call tool");

    let text = result.content[0].raw.as_text().expect("expected text");
    let guide: serde_json::Value = serde_json::from_str(&text.text).expect("failed to parse");

    assert_eq!(
        guide.get("id").and_then(|id| id.as_str()),
        Some("configuration")
    );
    assert!(guide.get("installation").is_some());
    assert!(guide.get("examples").is_some());

    let _ = mcp_client.cancel().await;
}

#[tokio::test]
async fn test_get_guide_by_search() {
    let router = create_test_router();
    let client = AxumTestClient::new(router, "/mcp");

    let transport = StreamableHttpClientTransport::with_client(client, test_config());
    let mcp_client = ().serve(transport).await.expect("failed to connect");

    // Search for "yaml" should return the configuration guide
    let result = mcp_client
        .call_tool(CallToolRequestParam {
            name: "get_guide".into(),
            arguments: json_args(serde_json::json!({ "search": "yaml config" })),
        })
        .await
        .expect("failed to call tool");

    let text = result.content[0].raw.as_text().expect("expected text");
    let guide: serde_json::Value = serde_json::from_str(&text.text).expect("failed to parse");

    // Should return the configuration guide directly (single match)
    assert_eq!(
        guide.get("id").and_then(|id| id.as_str()),
        Some("configuration")
    );

    let _ = mcp_client.cancel().await;
}

#[tokio::test]
async fn test_get_crate_info() {
    let router = create_test_router();
    let client = AxumTestClient::new(router, "/mcp");

    let transport = StreamableHttpClientTransport::with_client(client, test_config());
    let mcp_client = ().serve(transport).await.expect("failed to connect");

    // Get info for a specific crate
    let result = mcp_client
        .call_tool(CallToolRequestParam {
            name: "get_crate_info".into(),
            arguments: json_args(serde_json::json!({ "name": "apollo-configuration" })),
        })
        .await
        .expect("failed to call tool");

    let text = result.content[0].raw.as_text().expect("expected text");
    let crate_info: serde_json::Value = serde_json::from_str(&text.text).expect("failed to parse");

    assert_eq!(
        crate_info.get("name").and_then(|n| n.as_str()),
        Some("apollo-configuration")
    );
    assert!(crate_info.get("description").is_some());
    assert!(crate_info.get("features").is_some());

    let _ = mcp_client.cancel().await;
}

#[tokio::test]
async fn test_get_crate_info_unknown_crate() {
    let router = create_test_router();
    let client = AxumTestClient::new(router, "/mcp");

    let transport = StreamableHttpClientTransport::with_client(client, test_config());
    let mcp_client = ().serve(transport).await.expect("failed to connect");

    // Try to get info for a non-existent crate
    let result = mcp_client
        .call_tool(CallToolRequestParam {
            name: "get_crate_info".into(),
            arguments: json_args(serde_json::json!({ "name": "nonexistent-crate" })),
        })
        .await;

    assert!(result.is_err());

    let _ = mcp_client.cancel().await;
}

#[tokio::test]
async fn test_get_guide_unknown_id() {
    let router = create_test_router();
    let client = AxumTestClient::new(router, "/mcp");

    let transport = StreamableHttpClientTransport::with_client(client, test_config());
    let mcp_client = ().serve(transport).await.expect("failed to connect");

    let result = mcp_client
        .call_tool(CallToolRequestParam {
            name: "get_guide".into(),
            arguments: json_args(serde_json::json!({ "id": "nonexistent-guide" })),
        })
        .await;

    assert!(result.is_err());

    let _ = mcp_client.cancel().await;
}
