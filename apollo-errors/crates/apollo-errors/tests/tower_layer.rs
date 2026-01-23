//! Integration tests for the tower error layer with real error types

#![cfg(feature = "tower")]

mod common;

use std::convert::Infallible;
use std::future::Ready;
use std::task::{Context, Poll};

use apollo_errors::tower_http::{ErrorLayer, NegotiationConfig, Renderer};
use bytes::Bytes;
use common::{ErrorWithFields, ErrorWithHeaders, ErrorWithStatus, JsonRpcError};
use http::{Request, Response, StatusCode, header};
use http_body::Body;
use http_body_util::{Full, combinators::UnsyncBoxBody};
use tower::{BoxError, Layer, Service, ServiceExt};
use tower_test::mock;

// Use UnsyncBoxBody as the test body type - this ensures that the tower layer will work with any
// service that uses !Sync body types, including tower-http's Full body type.
type TestBody = UnsyncBoxBody<Bytes, Infallible>;

// Service that returns our real error types
#[derive(Clone)]
struct RealErrorService {
    error: ErrorWithFields,
}

impl Service<Request<()>> for RealErrorService {
    type Response = Response<TestBody>;
    type Error = ErrorWithFields;
    type Future = Ready<Result<Self::Response, Self::Error>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _req: Request<()>) -> Self::Future {
        std::future::ready(Err(self.error.clone()))
    }
}

// Helper to collect response body
async fn collect_body<B>(body: B) -> Vec<u8>
where
    B: http_body::Body,
    B::Error: std::fmt::Debug,
{
    use http_body_util::BodyExt;
    let collected = body.collect().await.unwrap();
    collected.to_bytes().to_vec()
}

#[tokio::test]
async fn test_real_error_with_fields_json() {
    let layer = ErrorLayer::new();
    let service = RealErrorService {
        error: ErrorWithFields::InvalidPort {
            port: 8080,
            config_file: "/etc/config.toml".to_string(),
        },
    };
    let mut service = layer.layer(service);

    let req = Request::builder()
        .header(header::ACCEPT, "application/json")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/json"
    );

    let body = collect_body(response.into_body()).await;
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();

    insta::assert_json_snapshot!(json, @r###"
    {
      "config_file": "/etc/config.toml",
      "error": "config::invalid_port",
      "message": "Invalid port",
      "port": 8080
    }
    "###);
}

#[tokio::test]
async fn test_real_error_with_fields_graphql() {
    let layer = ErrorLayer::new();
    let service = RealErrorService {
        error: ErrorWithFields::MissingConfig {
            expected_path: "/app/config.yaml".to_string(),
        },
    };
    let mut service = layer.layer(service);

    let req = Request::builder()
        .header(header::ACCEPT, "application/graphql-response+json")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);

    let body = collect_body(response.into_body()).await;
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();

    insta::assert_json_snapshot!(json, @r###"
    {
      "errors": [
        {
          "extensions": {
            "code": "config::missing",
            "expected_path": "/app/config.yaml"
          },
          "message": "Missing configuration"
        }
      ]
    }
    "###);
}

#[tokio::test]
async fn test_error_with_custom_http_status() {
    // Create mock service using tower_test
    let (mock_service, mut handle) = mock::pair::<Request<()>, Response<TestBody>>();
    let mut service = ErrorLayer::new().layer(mock_service);

    // Spawn task to handle mock service
    let handle_task = tokio::spawn(async move {
        let (request, send_response) = handle.next_request().await.expect("service not called");

        // Verify request
        assert_eq!(
            request.headers().get(header::ACCEPT).unwrap(),
            "application/json"
        );

        // Send error
        let error: BoxError = Box::new(ErrorWithStatus::NotFound);
        send_response.send_error(error);
    });

    let req = Request::builder()
        .header(header::ACCEPT, "application/json")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    // Should use the custom 404 status
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    handle_task.await.unwrap();
}

#[tokio::test]
async fn test_error_with_503_status() {
    // Create mock service using tower_test
    let (mock_service, mut handle) = mock::pair::<Request<()>, Response<TestBody>>();
    let mut service = ErrorLayer::new().layer(mock_service);

    // Spawn task to handle mock service
    let handle_task = tokio::spawn(async move {
        let (request, send_response) = handle.next_request().await.expect("service not called");

        // Verify request
        assert_eq!(
            request.headers().get(header::ACCEPT).unwrap(),
            "application/json"
        );

        // Send error
        let error: BoxError = Box::new(ErrorWithStatus::ServiceUnavailable);
        send_response.send_error(error);
    });

    let req = Request::builder()
        .header(header::ACCEPT, "application/json")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);

    handle_task.await.unwrap();
}

#[tokio::test]
async fn test_html_rendering() {
    let layer = ErrorLayer::new();
    let service = RealErrorService {
        error: ErrorWithFields::InvalidPort {
            port: 9000,
            config_file: "/etc/app.conf".to_string(),
        },
    };
    let mut service = layer.layer(service);

    let req = Request::builder()
        .header(header::ACCEPT, "text/html")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "text/html"
    );

    let body = collect_body(response.into_body()).await;
    let html = String::from_utf8(body).unwrap();

    insta::assert_snapshot!(html, @r#"
    <div class="error">
    <h3 class="error-code">config::invalid_port</h3>
    <p class="error-message">Invalid port</p>

    <div class="error-extensions">
    <div class="error-field"><span class="field-name">port:</span> <span class="field-value">9000</span></div>
    <div class="error-field"><span class="field-name">config_file:</span> <span class="field-value">/etc/app.conf</span></div>
    </div>
    </div>
    "#);
}

#[tokio::test]
async fn test_text_rendering() {
    let layer = ErrorLayer::new();
    let service = RealErrorService {
        error: ErrorWithFields::InvalidPort {
            port: 9000,
            config_file: "/etc/app.conf".to_string(),
        },
    };
    let mut service = layer.layer(service);

    let req = Request::builder()
        .header(header::ACCEPT, "text/plain")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "text/plain"
    );

    let body = collect_body(response.into_body()).await;
    let text = String::from_utf8(body).unwrap();

    insta::assert_snapshot!(text, @"[config::invalid_port] Invalid port");
}

#[tokio::test]
async fn test_graphql_legacy_content_type() {
    // When client requests application/json but we map it to GraphQL renderer
    let config = NegotiationConfig::new().with_mapping("application/json", Renderer::GraphQL);
    let layer = ErrorLayer::with_config(config);
    let service = RealErrorService {
        error: ErrorWithFields::InvalidPort {
            port: 8080,
            config_file: "/etc/config.toml".to_string(),
        },
    };
    let mut service = layer.layer(service);

    let req = Request::builder()
        .header(header::ACCEPT, "application/json")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    // Content-Type should be application/json (what was requested)
    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/json"
    );

    let body = collect_body(response.into_body()).await;
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();

    insta::assert_json_snapshot!(json, @r#"
    {
      "errors": [
        {
          "extensions": {
            "code": "config::invalid_port",
            "config_file": "/etc/config.toml",
            "port": 8080
          },
          "message": "Invalid port"
        }
      ]
    }
    "#);
}

#[tokio::test]
async fn test_content_negotiation_quality() {
    // Create mock service using tower_test
    let (mock_service, mut handle) = mock::pair::<Request<()>, Response<TestBody>>();
    let mut service = ErrorLayer::new().layer(mock_service);

    // Spawn task to handle mock service
    let handle_task = tokio::spawn(async move {
        let (request, send_response) = handle.next_request().await.expect("service not called");

        // Verify request
        assert_eq!(
            request.headers().get(header::ACCEPT).unwrap(),
            "application/json;q=0.5, text/html;q=0.9"
        );

        // Send error
        let error: BoxError = Box::new(ErrorWithStatus::BadRequest);
        send_response.send_error(error);
    });

    // HTML has higher quality, should be chosen
    let req = Request::builder()
        .header(header::ACCEPT, "application/json;q=0.5, text/html;q=0.9")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "text/html"
    );
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    handle_task.await.unwrap();
}

// Service that returns successful responses with a known body size
#[derive(Clone)]
struct SuccessService {
    body: Bytes,
}

impl Service<Request<()>> for SuccessService {
    type Response = Response<Full<Bytes>>;
    type Error = Infallible;
    type Future = Ready<Result<Self::Response, Self::Error>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _req: Request<()>) -> Self::Future {
        std::future::ready(Ok(Response::new(Full::new(self.body.clone()))))
    }
}

#[tokio::test]
async fn test_size_hint_preserved_for_success_response() {
    let body_content = Bytes::from_static(b"Hello, World!");
    let expected_size = body_content.len() as u64;

    let layer = ErrorLayer::new();
    let service = SuccessService { body: body_content };
    let mut service = layer.layer(service);

    let req = Request::builder().body(()).unwrap();
    let response = service.ready().await.unwrap().call(req).await.unwrap();

    // The size hint should be preserved through ErrorBody::Passthrough
    let size_hint = response.body().size_hint();
    assert_eq!(
        size_hint.exact(),
        Some(expected_size),
        "size_hint should report exact size for Full<Bytes> body"
    );
}

#[tokio::test]
async fn test_size_hint_preserved_for_error_response() {
    let layer = ErrorLayer::new();
    let service = RealErrorService {
        error: ErrorWithFields::InvalidPort {
            port: 8080,
            config_file: "/etc/config.toml".to_string(),
        },
    };
    let mut service = layer.layer(service);

    let req = Request::builder()
        .header(header::ACCEPT, "application/json")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    // Error responses use Full<Bytes> internally, so size_hint should be exact
    let size_hint = response.body().size_hint();
    assert!(
        size_hint.exact().is_some(),
        "size_hint should report exact size for error response body"
    );
}

#[tokio::test]
async fn test_jsonrpc_rendering() {
    let layer = ErrorLayer::new();
    let service = RealErrorService {
        error: ErrorWithFields::InvalidPort {
            port: 9000,
            config_file: "/etc/app.conf".to_string(),
        },
    };
    let mut service = layer.layer(service);

    let req = Request::builder()
        .header(header::ACCEPT, "application/json-rpc")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/json-rpc"
    );

    let body = collect_body(response.into_body()).await;
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();

    // JSON-RPC 2.0 response envelope with error object
    // Uses default code -32000 when no #[jsonrpc_code] is specified
    insta::assert_json_snapshot!(json, @r#"
    {
      "error": {
        "code": -32000,
        "data": {
          "config_file": "/etc/app.conf",
          "diagnostic_code": "config::invalid_port",
          "port": 9000
        },
        "message": "Invalid port"
      },
      "id": null,
      "jsonrpc": "2.0"
    }
    "#);
}

// Service that returns JsonRpcError with custom JSON-RPC codes
#[derive(Clone)]
struct JsonRpcErrorService {
    error: JsonRpcError,
}

impl Service<Request<()>> for JsonRpcErrorService {
    type Response = Response<TestBody>;
    type Error = JsonRpcError;
    type Future = Ready<Result<Self::Response, Self::Error>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _req: Request<()>) -> Self::Future {
        std::future::ready(Err(self.error.clone()))
    }
}

#[tokio::test]
async fn test_jsonrpc_with_custom_code() {
    let layer = ErrorLayer::new();
    let service = JsonRpcErrorService {
        error: JsonRpcError::MethodNotFound {
            method: "eth_call".to_string(),
        },
    };
    let mut service = layer.layer(service);

    let req = Request::builder()
        .header(header::ACCEPT, "application/json-rpc")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/json-rpc"
    );

    let body = collect_body(response.into_body()).await;
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();

    // JSON-RPC 2.0 response envelope with custom code -32601 (Method not found)
    insta::assert_json_snapshot!(json, @r#"
    {
      "error": {
        "code": -32601,
        "data": {
          "diagnostic_code": "jsonrpc::method_not_found",
          "method": "eth_call"
        },
        "message": "Method not found: eth_call"
      },
      "id": null,
      "jsonrpc": "2.0"
    }
    "#);
}

// Service that returns errors with http_header fields
#[derive(Clone)]
struct HeaderErrorService {
    error: ErrorWithHeaders,
}

impl Service<Request<()>> for HeaderErrorService {
    type Response = Response<TestBody>;
    type Error = ErrorWithHeaders;
    type Future = Ready<Result<Self::Response, Self::Error>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _req: Request<()>) -> Self::Future {
        std::future::ready(Err(self.error.clone()))
    }
}

#[tokio::test]
async fn test_http_headers_set_on_response() {
    let layer = ErrorLayer::new();
    let service = HeaderErrorService {
        error: ErrorWithHeaders::RateLimitExceeded {
            retry_after: 60,
            remaining: 0,
        },
    };
    let mut service = layer.layer(service);

    let req = Request::builder()
        .header(header::ACCEPT, "application/json")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    // Verify status code from #[http_status(429)]
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);

    // Verify custom headers from #[http_header] fields
    assert_eq!(
        response.headers().get("retry-after").unwrap(),
        "60"
    );
    assert_eq!(
        response.headers().get("x-ratelimit-remaining").unwrap(),
        "0"
    );

    // Verify content-type is still set
    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/json"
    );
}

#[tokio::test]
async fn test_http_headers_option_none_omitted() {
    let layer = ErrorLayer::new();
    let service = HeaderErrorService {
        error: ErrorWithHeaders::QuotaWarning { remaining: None },
    };
    let mut service = layer.layer(service);

    let req = Request::builder()
        .header(header::ACCEPT, "application/json")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    // Header should not be present when Option is None
    assert!(response.headers().get("x-ratelimit-remaining").is_none());
}

#[tokio::test]
async fn test_http_headers_option_some_included() {
    let layer = ErrorLayer::new();
    let service = HeaderErrorService {
        error: ErrorWithHeaders::QuotaWarning { remaining: Some(5) },
    };
    let mut service = layer.layer(service);

    let req = Request::builder()
        .header(header::ACCEPT, "application/json")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    // Header should be present when Option is Some
    assert_eq!(
        response.headers().get("x-ratelimit-remaining").unwrap(),
        "5"
    );
}
