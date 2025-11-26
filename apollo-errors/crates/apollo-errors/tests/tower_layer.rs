//! Integration tests for the tower error layer with real error types

#![cfg(feature = "tower")]

mod common;

use std::convert::Infallible;
use std::future::Ready;
use std::pin::Pin;
use std::task::{Context, Poll};

use apollo_errors::tower_http::{ErrorLayer, NegotiationConfig, Renderer};
use bytes::Bytes;
use common::{ErrorWithFields, ErrorWithRedaction, ErrorWithStatus, PrefixedError};
use http::{header, Request, Response, StatusCode};
use http_body::{Body, Frame};
use tower::{BoxError, Layer, Service, ServiceExt};
use tower_test::mock;

// Simple body type for testing
#[derive(Default)]
struct TestBody {
    data: Option<Bytes>,
}

impl Body for TestBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        if let Some(data) = self.data.take() {
            Poll::Ready(Some(Ok(Frame::data(data))))
        } else {
            Poll::Ready(None)
        }
    }

    fn is_end_stream(&self) -> bool {
        self.data.is_none()
    }
}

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

// Service that returns errors with redaction
#[derive(Clone)]
struct RedactionErrorService {
    error: ErrorWithRedaction,
}

impl Service<Request<()>> for RedactionErrorService {
    type Response = Response<TestBody>;
    type Error = ErrorWithRedaction;
    type Future = Ready<Result<Self::Response, Self::Error>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _req: Request<()>) -> Self::Future {
        std::future::ready(Err(self.error.clone()))
    }
}

// Service that returns prefixed errors
#[derive(Clone)]
struct PrefixedErrorService {
    error: PrefixedError,
}

impl Service<Request<()>> for PrefixedErrorService {
    type Response = Response<TestBody>;
    type Error = PrefixedError;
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
      "configFile": "/etc/config.toml",
      "error": "CONFIG_INVALID_PORT",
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
            "code": "CONFIG_MISSING",
            "expectedPath": "/app/config.yaml"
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
async fn test_error_with_redaction_json() {
    let layer = ErrorLayer::new();
    let service = RedactionErrorService {
        error: ErrorWithRedaction::AuthFailed {
            username: "admin".to_string(),
            password: "secret123".to_string(),
        },
    };
    let mut service = layer.layer(service);

    let req = Request::builder()
        .header(header::ACCEPT, "application/json")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    let body = collect_body(response.into_body()).await;
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();

    insta::assert_json_snapshot!(json, @r###"
    {
      "error": "AUTH_FAILED",
      "message": "Auth failed",
      "password": "********",
      "username": "admin"
    }
    "###);
}

#[tokio::test]
async fn test_error_with_card_redaction() {
    let layer = ErrorLayer::new();
    let service = RedactionErrorService {
        error: ErrorWithRedaction::PaymentFailed {
            card_number: "4111111111111111".to_string(),
        },
    };
    let mut service = layer.layer(service);

    let req = Request::builder()
        .header(header::ACCEPT, "application/json")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    let body = collect_body(response.into_body()).await;
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();

    insta::assert_json_snapshot!(json, @r###"
    {
      "cardNumber": "************1111",
      "error": "PAYMENT_FAILED",
      "message": "Payment failed"
    }
    "###);
}

#[tokio::test]
async fn test_prefixed_error() {
    let layer = ErrorLayer::new();
    let service = PrefixedErrorService {
        error: PrefixedError::ValidationFailed,
    };
    let mut service = layer.layer(service);

    let req = Request::builder()
        .header(header::ACCEPT, "application/json")
        .body(())
        .unwrap();

    let response = service.ready().await.unwrap().call(req).await.unwrap();

    let body = collect_body(response.into_body()).await;
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();

    insta::assert_json_snapshot!(json, @r###"
    {
      "error": "APOLLO_GRAPH_VALIDATION_FAILED",
      "message": "Graph validation failed"
    }
    "###);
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

    insta::assert_snapshot!(html, @r###"
    <div class="error">
    <h3 class="error-code">CONFIG_INVALID_PORT</h3>
    <p class="error-message">Invalid port</p>

    <div class="error-extensions">
    <div class="error-field"><span class="field-name">port:</span> <span class="field-value">9000</span></div>
    <div class="error-field"><span class="field-name">configFile:</span> <span class="field-value">/etc/app.conf</span></div>
    </div>
    </div>
    "###);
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

    insta::assert_snapshot!(text, @"[CONFIG_INVALID_PORT] Invalid port");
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

    insta::assert_json_snapshot!(json, @r###"
    {
      "errors": [
        {
          "extensions": {
            "code": "CONFIG_INVALID_PORT",
            "configFile": "/etc/config.toml",
            "port": 8080
          },
          "message": "Invalid port"
        }
      ]
    }
    "###);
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
