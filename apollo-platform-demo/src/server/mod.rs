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
mod rate_limit;

use std::net::SocketAddr;

use axum::{Router, routing::get};
use miette::{Context, IntoDiagnostic, Result};
use rmcp::transport::streamable_http_server::{
    StreamableHttpService, session::local::LocalSessionManager,
};
use tower::ServiceBuilder;
use tower_http::{
    ServiceBuilderExt,
    request_id::MakeRequestUuid,
    trace::{DefaultMakeSpan, DefaultOnResponse, TraceLayer},
};
use tracing::Level;

use crate::config::Config;
use apollo_platform_demo::ApolloPlatformServer;

/// Runs the HTTP server with the given configuration.
pub async fn run(config: Config) -> Result<()> {
    let addr = config.socket_addr()?;
    let app = build_app(&config)?;

    tracing::info!("listening on {addr}");
    tracing::info!("MCP endpoint: http://{}{}", addr, config.mcp.path);
    tracing::info!("health endpoint: http://{}{}", addr, config.health.path);

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .into_diagnostic()
        .wrap_err("failed to bind to address")?;

    // `into_make_service_with_connect_info` extracts client IP for rate limiting.
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .into_diagnostic()
    .wrap_err("server error")?;

    tracing::info!("shutdown complete");
    Ok(())
}

/// Builds the axum router with all routes and middleware.
///
/// # Middleware Stack (request order, top to bottom)
///
/// 1. **ErrorLayer** - Catches errors from inner layers and converts them to HTTP responses
///    using content negotiation (JSON for API clients, HTML for browsers).
/// 2. **RequestId** - Generates a unique request ID for tracing.
/// 3. **TraceLayer** - Logs request/response with the request ID in the span.
/// 4. **PropagateRequestId** - Copies the request ID to the response headers.
/// 5. **RateLimitLayer** - Applies rate limiting and converts 429 responses to errors.
///
/// The ErrorLayer must be first because RateLimitLayer returns errors (not 429 responses)
/// that need to be converted to HTTP responses with proper content negotiation.
fn build_app(config: &Config) -> Result<Router> {
    // The MCP service handles the Model Context Protocol over HTTP.
    // `LocalSessionManager` manages session state in-memory (not distributed).
    let mcp_service = StreamableHttpService::new(
        || Ok(ApolloPlatformServer::new()),
        LocalSessionManager::default().into(),
        Default::default(),
    );

    let middleware = ServiceBuilder::new()
        .set_x_request_id(MakeRequestUuid)
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(DefaultMakeSpan::new().level(Level::INFO))
                .on_response(DefaultOnResponse::new().level(Level::INFO)),
        )
        .layer(apollo_cors::CorsLayer::new(config.cors.clone()))
        .layer(apollo_errors::tower_http::ErrorLayer::new())
        .propagate_x_request_id()
        .layer(rate_limit::RateLimitLayer::new(&config.rate_limit));

    Ok(Router::new()
        .route(&config.health.path, get(health::health))
        .nest_service(&config.mcp.path, mcp_service)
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
        () = ctrl_c => tracing::info!("received Ctrl+C"),
        () = terminate => tracing::info!("received SIGTERM"),
    }

    tracing::info!("starting graceful shutdown");
}
