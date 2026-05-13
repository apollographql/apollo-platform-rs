//! HTTP server setup with middleware stack.
//!
//! This module demonstrates the recommended pattern for building an axum server with tower
//! middleware. The key concepts are:
//!
//! - **Layer ordering**: Layers are applied in the order they're added to `ServiceBuilder`.
//!   The first layer receives the request first and the response last (like an onion).
//! - **Error handling**: `ErrorLayer` from `apollo-errors` must be outermost to catch errors
//!   from inner layers and convert them to appropriate HTTP responses.
//! - **Graceful shutdown**: The server listens for SIGTERM/SIGINT and completes in-flight
//!   requests before shutting down.

mod health;
mod metrics;

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, atomic::AtomicBool},
};

use crate::{
    auth::AuthLayer,
    config::Config,
    mcp::{CalculatorServer, GatewayConfig, McpGateway, ServerConfig, WeatherServer},
};
use apollo_errors::{
    CodeCase, FieldCase, FormatConfig,
    tower_http::{ErrorLayer, NegotiationConfig, Renderer},
};
use apollo_opentelemetry::{
    Telemetry, default_instrumentation_scope, tower::ServiceBuilderExt as OtelServiceBuilderExt,
};
use axum::{Router, extract::ConnectInfo, routing::get};
use miette::{Context, IntoDiagnostic, Result};
use opentelemetry::{
    KeyValue,
    metrics::MeterProvider,
    trace::{SpanBuilder, SpanKind},
};
use rmcp::transport::streamable_http_server::{
    StreamableHttpService, session::local::LocalSessionManager,
};
use tower::ServiceBuilder;
use tower_http::{ServiceBuilderExt, request_id::MakeRequestUuid};

/// Runs the HTTP server with the given configuration.
pub(crate) async fn run(config: Config, telemetry: &Telemetry) -> Result<()> {
    let addr = config.socket_addr()?;
    let app = build_app(&config, telemetry)?;

    log::info!("listening on {addr}");
    log::info!("MCP gateway: http://{}{}", addr, config.mcp.path);
    log::info!("mock calculator: http://{}/mock/calculator", addr);
    log::info!("mock weather: http://{}/mock/weather", addr);
    log::info!("health endpoint: http://{}{}", addr, config.health.path);

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .into_diagnostic()
        .wrap_err("failed to bind to address")?;

    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();

    let server = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        let _ = shutdown_rx.await;
    });

    // Wait for shutdown signal, then give server time to drain connections
    tokio::select! {
        result = server => {
            result.into_diagnostic().wrap_err("server error")?;
        }
        () = shutdown_signal() => {
            log::info!("starting graceful shutdown");
            let _ = shutdown_tx.send(());

            // Give connections time to drain before forcing exit
            tokio::time::sleep(SHUTDOWN_TIMEOUT).await;
            log::warn!("shutdown timeout reached, forcing exit");
        }
    }

    log::info!("shutdown complete");
    Ok(())
}

const SHUTDOWN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Negotiation config for the error layers.
///
/// Overrides `Renderer::Json` to use `camelCase` field names and `SCREAMING_SNAKE_CASE`
/// error codes so JSON responses match common REST/JS conventions. Other renderers
/// (GraphQL, HTML, text, JSON-RPC) keep their built-in defaults.
fn error_negotiation_config() -> NegotiationConfig {
    NegotiationConfig::new().with_format_config(
        Renderer::Json,
        FormatConfig {
            field_case: FieldCase::CamelCase,
            code_case: CodeCase::ScreamingSnakeCase,
        },
    )
}

/// Builds the axum router with all routes and middleware.
///
/// # Route Structure
///
/// - `/health` - Health check endpoint
/// - `/mock/calculator` - Mock calculator MCP server (requires calc:use claim)
/// - `/mock/weather` - Mock weather MCP server (public)
/// - `/mcp` - Gateway that proxies to downstream servers, filtering by claims
///
/// # Middleware Stack (request order, top to bottom)
///
/// 1. **RequestId** - Generates a unique request ID for tracing.
/// 2. **TraceLayer** - Logs request/response with the request ID in the span.
/// 3. **CorsLayer** - Handles CORS preflight requests.
/// 4. **ErrorLayer** - Catches errors and converts them to HTTP responses. JSON responses
///    are rendered with `camelCase` field names and `SCREAMING_SNAKE_CASE` error codes
///    (see [`error_negotiation_config`]).
/// 5. **PropagateRequestId** - Copies the request ID to the response headers.
fn build_app(config: &Config, telemetry: &Telemetry) -> Result<Router> {
    // Create mock MCP services
    let calculator_service = StreamableHttpService::new(
        || Ok(CalculatorServer::new()),
        LocalSessionManager::default().into(),
        Default::default(),
    );

    // Share forecast state across all weather server sessions so toggle persists
    let weather_forecast_enabled = Arc::new(AtomicBool::new(true));
    let weather_service = StreamableHttpService::new(
        {
            let forecast_enabled = weather_forecast_enabled.clone();
            move || Ok(WeatherServer::with_state(forecast_enabled.clone()))
        },
        LocalSessionManager::default().into(),
        Default::default(),
    );

    // Create gateway configuration
    let servers: HashMap<String, ServerConfig> = config
        .mcp_servers
        .iter()
        .map(|(name, cfg)| {
            (
                name.clone(),
                ServerConfig {
                    url: cfg.url.to_string(),
                    required_claims: cfg.required_claims.clone(),
                },
            )
        })
        .collect();

    let gateway_config = GatewayConfig {
        servers: Arc::new(servers),
        jwt_secret: Arc::from(config.auth.jwt_secret.unredact().to_string()),
    };

    // Create gateway MCP service with auth and error layers
    // Auth layer validates JWT before request reaches rmcp (avoids session cleanup noise)
    // Error layer converts auth errors to proper HTTP responses, using the same JSON
    // formatting as the outer middleware stack (see error_negotiation_config).
    let gateway_service = ServiceBuilder::new()
        .layer(ErrorLayer::with_config(error_negotiation_config()))
        .layer(AuthLayer::new(
            config.auth.jwt_secret.unredact().to_string(),
        ))
        .service(StreamableHttpService::new(
            McpGateway::factory(gateway_config),
            LocalSessionManager::default().into(),
            Default::default(),
        ));

    // Create HTTP request duration histogram if metrics are enabled
    let request_duration_histogram = telemetry.meter_provider().map(|mp| {
        mp.meter("http.server")
            .f64_histogram("http.server.request.duration")
            .with_description("Duration of HTTP server requests in milliseconds")
            .with_unit("ms")
            .build()
    });

    let middleware = ServiceBuilder::new()
        .set_x_request_id(MakeRequestUuid)
        .option_layer(request_duration_histogram.map(metrics::HttpMetricsLayer::new))
        .http_server_propagation() // @readme:server-propagation
        .traced(
            default_instrumentation_scope!(),
            |req: &http::Request<axum::body::Body>| {
                // @readme:traced-layer
                SpanBuilder::from_name("http.server")
                    .with_kind(SpanKind::Server)
                    .with_attributes([
                        KeyValue::new("http.request.method", req.method().as_str().to_owned()),
                        KeyValue::new("url.path", req.uri().path().to_owned()),
                    ])
            },
        )
        // Store trace context in request extensions so it survives rmcp's task spawning.
        // This must come after traced() so the http.server span is included in the context.
        .layer(crate::mcp::StoreContextLayer::new())
        .layer(apollo_cors::CorsLayer::new(config.cors.clone())) // @readme:cors-layer
        .layer(ErrorLayer::with_config(error_negotiation_config())) // @readme:error-layer
        .record_result() // @readme:record-result
        .option_layer(
            config
                .qos
                .timeout
                .map(|duration| apollo_qos::timeout::TimeoutLayer::new(*duration)),
        )
        .option_layer(config.qos.concurrency.map(|config| {
            apollo_qos::concurrency_limit::ConcurrencyLimitLayer::new("server", config)
        }))
        .option_layer(config.qos.rate_limit.as_ref().map(|rate_limit_config| {
            apollo_qos::rate_limit::RateLimitLayer::with_key(
                "server",
                rate_limit_config.clone(),
                |req: &http::Request<axum::body::Body>| {
                    Ok::<_, std::convert::Infallible>(
                        req.extensions()
                            .get::<ConnectInfo<SocketAddr>>()
                            .expect("guaranteed to exist by into_make_service_with_connect_info")
                            .0
                            .to_string(),
                    )
                },
            )
        }))
        .propagate_x_request_id()
        // The axum `Route` has an Infallible error type; the layers above can all produce
        // `tower::BoxError`s so we have to cast the error type of the inner service to match up.
        .map_err(Into::into);

    Ok(Router::new()
        .route(&config.health.path, get(health::health))
        .nest_service("/mock/calculator", calculator_service)
        .nest_service("/mock/weather", weather_service)
        .nest_service(&config.mcp.path, gateway_service)
        .layer(middleware))
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install SIGTERM handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
    () = ctrl_c => log::info ! ("received Ctrl+C"),
    () = terminate => log::info ! ("received SIGTERM"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use http::{Request, StatusCode};
    use tower::ServiceExt;

    fn test_config() -> Config {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(
            &path,
            r#"
auth:
  jwt_secret: "test-secret"
mcp_servers:
  calculator:
    url: "http://localhost:9999/mock/calculator"
    required_claims:
      - "calc:use"
"#,
        )
        .unwrap();
        Config::load(&path).unwrap()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn build_app_creates_router() {
        let config = test_config();
        let app = build_app(&config, &Telemetry::none());
        assert!(app.is_ok(), "build_app should succeed");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn health_endpoint_returns_ok() {
        let config = test_config();
        let app = build_app(&config, &Telemetry::none()).unwrap();

        let request = Request::builder()
            .uri("/health")
            .body(Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn custom_health_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(
            &path,
            r#"
health:
  path: "/healthz"
auth:
  jwt_secret: "test-secret"
"#,
        )
        .unwrap();
        let config = Config::load(&path).unwrap();
        let app = build_app(&config, &Telemetry::none()).unwrap();

        // Custom path should work
        let request = Request::builder()
            .uri("/healthz")
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        // Default path should not exist
        let request = Request::builder()
            .uri("/health")
            .body(Body::empty())
            .unwrap();
        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn unknown_route_returns_404() {
        let config = test_config();
        let app = build_app(&config, &Telemetry::none()).unwrap();

        let request = Request::builder()
            .uri("/nonexistent")
            .body(Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn response_includes_request_id() {
        let config = test_config();
        let app = build_app(&config, &Telemetry::none()).unwrap();

        let request = Request::builder()
            .uri("/health")
            .body(Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();

        assert!(
            response.headers().contains_key("x-request-id"),
            "response should include x-request-id header"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn rate_limited() {
        let config = apollo_configuration::parse_yaml::<Config>(
            r#"
auth:
  jwt_secret: "test-secret"
qos:
  concurrency: 1
  timeout: 10s
  rate_limit: { period: 1min, limit: 1 }
mcp_servers:
  calculator:
    url: "http://localhost:9999/mock/calculator"
        "#,
            &Default::default(),
        )
        .unwrap();
        let app = build_app(&config, &Telemetry::none()).expect("build_app should succeed");

        let fake_connect_info: ConnectInfo<SocketAddr> =
            ConnectInfo("1.2.3.4:5678".parse().unwrap());

        let mut request = Request::get("/health").body(Body::empty()).unwrap();
        request.extensions_mut().insert(fake_connect_info);

        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let mut request = Request::get("/health").body(Body::empty()).unwrap();
        request.extensions_mut().insert(fake_connect_info);

        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    /// The rate-limit response goes through the outer `ErrorLayer`, which is configured
    /// with `error_negotiation_config()`. A JSON `Accept` header should produce an error
    /// code in SCREAMING_SNAKE_CASE (default for `QosError` is `qos::rate_limited`).
    #[tokio::test]
    async fn json_error_response_uses_configured_format() {
        use http_body_util::BodyExt;

        let config = apollo_configuration::parse_yaml::<Config>(
            r#"
auth:
  jwt_secret: "test-secret"
qos:
  rate_limit: { period: 1min, limit: 1 }
"#,
            &Default::default(),
        )
        .unwrap();
        let app = build_app(&config, &Telemetry::none()).expect("build_app should succeed");

        let fake_connect_info: ConnectInfo<SocketAddr> =
            ConnectInfo("1.2.3.4:5678".parse().unwrap());

        // Consume the single allowed request so the next one is rate-limited.
        let mut request = Request::get("/health").body(Body::empty()).unwrap();
        request.extensions_mut().insert(fake_connect_info);
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let mut request = Request::get("/health")
            .header(http::header::ACCEPT, "application/json")
            .body(Body::empty())
            .unwrap();
        request.extensions_mut().insert(fake_connect_info);

        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);

        let body = response.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();

        assert_eq!(
            json["error"], "QOS_RATE_LIMITED",
            "code should be SCREAMING_SNAKE_CASE per error_negotiation_config"
        );
    }

    /// Companion to the rate-limit test above: posts a malformed Authorization header to the
    /// gateway path, which `AuthLayer` rejects with `AuthError::InvalidAuthHeader { auth_scheme }`.
    /// The inner `ErrorLayer` renders that as JSON using `error_negotiation_config()`, so the
    /// `auth_scheme` extension field key should be camelCase (`authScheme`).
    #[tokio::test]
    async fn json_error_response_uses_camel_case_field_names() {
        use http_body_util::BodyExt;

        let config = test_config();
        let app = build_app(&config, &Telemetry::none()).expect("build_app should succeed");

        let request = Request::post(&config.mcp.path)
            .header(http::header::AUTHORIZATION, "Basic dXNlcjpwYXNz")
            .header(http::header::ACCEPT, "application/json")
            .body(Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

        let body = response.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();

        assert_eq!(
            json["error"], "AUTH_INVALID_HEADER",
            "code should be SCREAMING_SNAKE_CASE per error_negotiation_config"
        );
        assert_eq!(
            json["authScheme"], "Basic",
            "extension field name should be camelCase per error_negotiation_config"
        );
        assert!(
            json.get("auth_scheme").is_none(),
            "snake_case field should NOT appear when camelCase override is active"
        );
    }
}
