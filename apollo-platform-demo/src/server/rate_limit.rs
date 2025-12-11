//! Rate limiting middleware with error integration.
//!
//! This module demonstrates how to wrap a third-party tower layer (`tower_governor`) with custom
//! behavior. The pattern shown here:
//!
//! 1. **Wraps an existing layer** - `RateLimitLayer` contains a `GovernorLayer` internally.
//! 2. **Transforms responses to errors** - Converts 429 responses to `RateLimitError` so the
//!    `ErrorLayer` can apply content negotiation (JSON/HTML based on Accept header).
//! 3. **Integrates with apollo-errors** - The error type uses `#[derive(Error, Diagnostic)]`
//!    with `#[http_status(429)]` for automatic HTTP status code mapping.
//!
//! # Why convert 429 to an error?
//!
//! The governor layer returns a plain 429 response. By converting it to an error, we get:
//! - Content negotiation (JSON for API clients, HTML for browsers)
//! - Consistent error format across the application
//! - Rate limit details (retry_after, limit, remaining) in the error response

use std::{future::Future, pin::Pin, sync::Arc, task::Poll};

use apollo_errors::Error;
use axum::body::Body;
use axum::http::{HeaderMap, Response, StatusCode};
use governor::middleware::{NoOpMiddleware, StateInformationMiddleware};
use miette::Diagnostic;
use pin_project_lite::pin_project;
use tower::util::Either;
use tower_governor::{
    GovernorLayer, governor::GovernorConfigBuilder, key_extractor::PeerIpKeyExtractor,
};

use crate::config::{RateLimitConfig, RateLimitHeaders};

// Type aliases to keep the generic types manageable.
type NoOpGovernorLayer = GovernorLayer<PeerIpKeyExtractor, NoOpMiddleware, Body>;
type HeadersGovernorLayer = GovernorLayer<PeerIpKeyExtractor, StateInformationMiddleware, Body>;
type GovernorLayerVariant = Either<NoOpGovernorLayer, HeadersGovernorLayer>;

/// Rate limit error with state information for content negotiation.
#[derive(Debug, Error, Diagnostic, Clone)]
#[error("Rate limit exceeded. Try again in {retry_after} seconds.")]
#[diagnostic(code(rate_limit::too_many_requests))]
#[http_status(429)]
pub struct RateLimitError {
    /// Seconds until the rate limit resets
    #[extension]
    pub retry_after: u64,

    /// Maximum requests allowed in the window
    #[extension]
    pub limit: u64,

    /// Remaining requests in the current window
    #[extension]
    pub remaining: u64,
}

impl RateLimitError {
    /// Extract rate limit info from response headers.
    fn from_headers(headers: &HeaderMap) -> Self {
        let retry_after = headers
            .get("retry-after")
            .or_else(|| headers.get("x-ratelimit-after"))
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);

        let limit = headers
            .get("x-ratelimit-limit")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);

        let remaining = headers
            .get("x-ratelimit-remaining")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);

        Self {
            retry_after,
            limit,
            remaining,
        }
    }
}

/// Rate limiting layer that converts 429 responses into errors for content negotiation.
#[derive(Clone)]
pub struct RateLimitLayer {
    governor: GovernorLayerVariant,
}

impl RateLimitLayer {
    /// Creates a new rate limit layer from the configuration.
    pub fn new(config: &RateLimitConfig) -> Self {
        let governor = match config.headers {
            RateLimitHeaders::Disabled => Either::Left(create_noop_layer(config)),
            RateLimitHeaders::Enabled => Either::Right(create_headers_layer(config)),
        };
        Self { governor }
    }
}

impl<S> tower::Layer<S> for RateLimitLayer
where
    S: Clone,
{
    type Service = RateLimitService<
        Either<
            <NoOpGovernorLayer as tower::Layer<S>>::Service,
            <HeadersGovernorLayer as tower::Layer<S>>::Service,
        >,
    >;

    fn layer(&self, inner: S) -> Self::Service {
        let governor_service = match &self.governor {
            Either::Left(layer) => Either::Left(layer.layer(inner)),
            Either::Right(layer) => Either::Right(layer.layer(inner)),
        };
        RateLimitService {
            inner: governor_service,
        }
    }
}

fn create_noop_layer(config: &RateLimitConfig) -> NoOpGovernorLayer {
    let governor_config = Arc::new(
        GovernorConfigBuilder::default()
            .per_second(config.per_second)
            .burst_size(config.burst_size)
            .finish()
            .expect("invalid rate limit configuration"),
    );
    GovernorLayer::new(governor_config)
}

fn create_headers_layer(config: &RateLimitConfig) -> HeadersGovernorLayer {
    let governor_config = Arc::new(
        GovernorConfigBuilder::default()
            .per_second(config.per_second)
            .burst_size(config.burst_size)
            .use_headers()
            .finish()
            .expect("invalid rate limit configuration"),
    );
    GovernorLayer::new(governor_config)
}

/// Service that applies rate limiting and converts 429 responses into `RateLimitError`.
#[derive(Debug, Clone)]
pub struct RateLimitService<S> {
    inner: S,
}

impl<S, ReqBody> tower::Service<axum::http::Request<ReqBody>> for RateLimitService<S>
where
    S: tower::Service<axum::http::Request<ReqBody>, Response = Response<Body>>,
    S::Error: Into<tower::BoxError>,
{
    type Response = Response<Body>;
    type Error = tower::BoxError;
    type Future = RateLimitFuture<S::Future>;

    fn poll_ready(&mut self, cx: &mut std::task::Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx).map_err(Into::into)
    }

    fn call(&mut self, req: axum::http::Request<ReqBody>) -> Self::Future {
        RateLimitFuture {
            inner: self.inner.call(req),
        }
    }
}

pin_project! {
    /// Future that converts 429 responses into `RateLimitError`.
    pub struct RateLimitFuture<F> {
        #[pin]
        inner: F,
    }
}

impl<F, E> Future for RateLimitFuture<F>
where
    F: Future<Output = Result<Response<Body>, E>>,
    E: Into<tower::BoxError>,
{
    type Output = Result<Response<Body>, tower::BoxError>;

    fn poll(self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Self::Output> {
        let this = self.project();
        match this.inner.poll(cx) {
            Poll::Ready(Ok(response)) => {
                if response.status() == StatusCode::TOO_MANY_REQUESTS {
                    let error = RateLimitError::from_headers(response.headers());
                    Poll::Ready(Err(Box::new(error) as tower::BoxError))
                } else {
                    Poll::Ready(Ok(response))
                }
            }
            Poll::Ready(Err(e)) => Poll::Ready(Err(e.into())),
            Poll::Pending => Poll::Pending,
        }
    }
}
