//! Integration tests demonstrating different rate limiting strategies.

use apollo_qos::rate_limit::strategy::{ByForwardedIp, FromExtensions};
use apollo_qos::rate_limit::{RateLimitConfig, RateLimitKey, RateLimitLayer};
use http::{Request, Response, StatusCode};
use tower::{ServiceBuilder, ServiceExt};

fn config() -> RateLimitConfig {
    apollo_configuration::parse_yaml(
        r#"
        period: 1min
        limit: 2
    "#,
        &Default::default(),
    )
    .expect("valid config")
}

fn ok_service() -> impl tower::Service<
    Request<()>,
    Response = Response<String>,
    Error = tower::BoxError,
    Future = impl Send,
> + Clone {
    tower::service_fn(|_req: Request<()>| async {
        Ok::<_, tower::BoxError>(Response::new("ok".to_string()))
    })
}

/// Rate limiting by client IP from X-Forwarded-For header.
///
/// This is the simplest approach when your infrastructure provides client IPs via this header.
#[tokio::test]
async fn rate_limit_by_forwarded_ip() {
    let service = ServiceBuilder::new()
        .layer(RateLimitLayer::new(config(), ByForwardedIp))
        .service(ok_service());

    // Requests from client A
    let req_client_a = || {
        Request::builder()
            .header("X-Forwarded-For", "192.168.1.100")
            .body(())
            .unwrap()
    };

    // Requests from client B
    let req_client_b = || {
        Request::builder()
            .header("X-Forwarded-For", "192.168.1.200")
            .body(())
            .unwrap()
    };

    // Client A: 2 requests allowed, 3rd is rate limited
    assert!(service.clone().oneshot(req_client_a()).await.is_ok());
    assert!(service.clone().oneshot(req_client_a()).await.is_ok());
    let err = service.clone().oneshot(req_client_a()).await.unwrap_err();
    assert!(err.to_string().contains("rate limited"));

    // Client B: independent limit, 2 requests allowed
    assert!(service.clone().oneshot(req_client_b()).await.is_ok());
    assert!(service.clone().oneshot(req_client_b()).await.is_ok());
    let err = service.clone().oneshot(req_client_b()).await.unwrap_err();
    assert!(err.to_string().contains("rate limited"));
}

/// Rate limiting using key from request extensions.
///
/// Use this when you need extensibility - an earlier layer populates the key, and intermediate
/// layers (like user plugins) can override it before rate limiting is applied.
#[tokio::test]
async fn rate_limit_from_extensions() {
    let service = ServiceBuilder::new()
        // First layer: compute and store the key in extensions
        .layer(RateLimitKey::provide(|req: &Request<()>| {
            // Key by a custom header (e.g., tenant ID)
            req.headers()
                .get("X-Tenant-Id")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string())
                .ok_or_else(|| tower::BoxError::from("Missing tenant ID"))
        }))
        // Rate limit layer reads the key from extensions
        .layer(RateLimitLayer::new(config(), FromExtensions))
        .service(ok_service());

    // Requests from tenant A
    let req_tenant_a = || {
        Request::builder()
            .header("X-Tenant-Id", "tenant-a")
            .body(())
            .unwrap()
    };

    // Requests from tenant B
    let req_tenant_b = || {
        Request::builder()
            .header("X-Tenant-Id", "tenant-b")
            .body(())
            .unwrap()
    };

    // Tenant A: 2 requests allowed
    assert!(service.clone().oneshot(req_tenant_a()).await.is_ok());
    assert!(service.clone().oneshot(req_tenant_a()).await.is_ok());
    let err = service.clone().oneshot(req_tenant_a()).await.unwrap_err();
    assert!(err.to_string().contains("rate limited"));

    // Tenant B: independent limit
    assert!(service.clone().oneshot(req_tenant_b()).await.is_ok());
    assert!(service.clone().oneshot(req_tenant_b()).await.is_ok());
    let err = service.clone().oneshot(req_tenant_b()).await.unwrap_err();
    assert!(err.to_string().contains("rate limited"));
}

/// Rate limiting with a custom inline function.
///
/// Use `RateLimitLayer::with_fn` when you need custom key extraction logic.
#[tokio::test]
async fn rate_limit_with_custom_function() {
    // Key by API key from a custom header
    let service = ServiceBuilder::new()
        .layer(RateLimitLayer::with_fn(config(), |req: &Request<()>| {
            req.headers()
                .get("Authorization")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.strip_prefix("Bearer "))
                .map(|token| token.to_string())
                .ok_or_else(|| tower::BoxError::from("Missing or invalid Authorization header"))
        }))
        .service(ok_service());

    // Requests with API key A
    let req_key_a = || {
        Request::builder()
            .header("Authorization", "Bearer api-key-a")
            .body(())
            .unwrap()
    };

    // Requests with API key B
    let req_key_b = || {
        Request::builder()
            .header("Authorization", "Bearer api-key-b")
            .body(())
            .unwrap()
    };

    // API key A: 2 requests allowed
    assert!(service.clone().oneshot(req_key_a()).await.is_ok());
    assert!(service.clone().oneshot(req_key_a()).await.is_ok());
    let err = service.clone().oneshot(req_key_a()).await.unwrap_err();
    assert!(err.to_string().contains("rate limited"));

    // API key B: independent limit
    assert!(service.clone().oneshot(req_key_b()).await.is_ok());
    assert!(service.clone().oneshot(req_key_b()).await.is_ok());
    let err = service.clone().oneshot(req_key_b()).await.unwrap_err();
    assert!(err.to_string().contains("rate limited"));
}

/// Demonstrates error handling when the key cannot be extracted.
#[tokio::test]
async fn rate_limit_missing_key_returns_error() {
    let service = ServiceBuilder::new()
        .layer(RateLimitLayer::new(config(), ByForwardedIp))
        .service(ok_service());

    // Request without X-Forwarded-For header
    let req = Request::builder().body(()).unwrap();

    let err = service.oneshot(req).await.unwrap_err();
    // Should get an error about missing key, not a rate limit error
    assert!(
        err.to_string().contains("Missing")
            || err.to_string().contains("key")
            || err.to_string().contains("extensions"),
        "Expected missing key error, got: {err}"
    );
}

/// Demonstrates using ErrorLayer to convert rate limit errors to HTTP responses.
#[tokio::test]
async fn rate_limit_with_error_layer_returns_429() {
    use apollo_errors::tower_http::ErrorLayer;

    let service = ServiceBuilder::new()
        .layer(ErrorLayer::new())
        .layer(RateLimitLayer::new(config(), ByForwardedIp))
        .service(ok_service());

    let req = || {
        Request::builder()
            .header("X-Forwarded-For", "10.0.0.1")
            .header("Accept", "application/json")
            .body(())
            .unwrap()
    };

    // Exhaust the limit
    assert!(service.clone().oneshot(req()).await.is_ok());
    assert!(service.clone().oneshot(req()).await.is_ok());

    // Third request should return 429 response (not an error)
    let response = service
        .clone()
        .oneshot(req())
        .await
        .expect("should be a response, not an error");
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
}

/// Demonstrates that the rate limiting layer is protocol-agnostic.
///
/// This test uses a custom non-HTTP request type with `KeyFn` to show that
/// rate limiting can work with any service, not just HTTP.
#[tokio::test]
async fn rate_limit_non_http_service() {
    // A custom request type (not HTTP)
    #[derive(Clone)]
    struct GrpcRequest {
        user_id: String,
        #[allow(dead_code)]
        method: String,
    }

    // A custom response type
    #[derive(Debug)]
    struct GrpcResponse {
        #[allow(dead_code)]
        message: String,
    }

    // Service that handles our custom request type
    let service = tower::service_fn(|req: GrpcRequest| async move {
        Ok::<_, tower::BoxError>(GrpcResponse {
            message: format!("Hello, {}!", req.user_id),
        })
    });

    // Key by user_id from our custom request type
    let service = ServiceBuilder::new()
        .layer(RateLimitLayer::with_fn(config(), |req: &GrpcRequest| {
            Ok::<_, tower::BoxError>(req.user_id.clone())
        }))
        .service(service);

    let req_user_a = || GrpcRequest {
        user_id: "user-a".to_string(),
        method: "SayHello".to_string(),
    };

    let req_user_b = || GrpcRequest {
        user_id: "user-b".to_string(),
        method: "SayHello".to_string(),
    };

    // User A: 2 requests allowed (limit is 2)
    assert!(service.clone().oneshot(req_user_a()).await.is_ok());
    assert!(service.clone().oneshot(req_user_a()).await.is_ok());
    let err = service.clone().oneshot(req_user_a()).await.unwrap_err();
    assert!(err.to_string().contains("rate limited"));

    // User B: independent limit
    assert!(service.clone().oneshot(req_user_b()).await.is_ok());
    assert!(service.clone().oneshot(req_user_b()).await.is_ok());
    let err = service.clone().oneshot(req_user_b()).await.unwrap_err();
    assert!(err.to_string().contains("rate limited"));
}
