//! Key extraction strategies for rate limiting.

use super::RateLimitKey;
use crate::error::QosError;
use http::Request;
use std::sync::Arc;
use tower::BoxError;

/// A strategy for extracting a rate limit key from a request.
///
/// This trait is generic over the request type, making the rate limiting layer protocol-agnostic.
/// For HTTP services, use built-in strategies like [`ByForwardedIp`] or [`FromExtensions`].
/// For non-HTTP services, implement this trait or pass a closure directly to
/// [`RateLimitLayer::new`].
///
/// # Type Parameters
/// - `Req`: The request type to extract keys from.
pub trait KeyStrategy<Req>: Clone + Send + Sync + 'static {
    /// Extract a rate limit key from the request.
    ///
    /// Return `Ok(key)` to apply rate limiting under that key, or `Err` to reject the request.
    fn extract(&self, req: &Req) -> Result<RateLimitKey, BoxError>;
}

/// Strategy that reads the rate limit key from request extensions.
///
/// Use this when you want to populate the key in an earlier layer, allowing intermediate layers
/// to override it (e.g., for user plugins or WASM extensibility).
///
/// # Example
/// ```rust
/// use tower::ServiceBuilder;
/// use apollo_qos::rate_limit::{RateLimitConfig, RateLimitKey, RateLimitLayer};
/// use apollo_qos::rate_limit::strategy::FromExtensions;
///
/// let config: RateLimitConfig = apollo_configuration::parse_yaml(r#"
///     period: 1s
///     limit: 10
/// "#, &Default::default()).expect("valid config");
///
/// let service = tower::service_fn(async |_req: http::Request<()>| {
///     Ok::<_, tower::BoxError>(http::Response::new("ok".to_string()))
/// });
///
/// let service = ServiceBuilder::new()
///     // Populate the key in an earlier layer
///     .layer(RateLimitKey::provide(|req: &http::Request<()>| {
///         client_ip::rightmost_x_forwarded_for(req.headers())
///             .map(|ip| ip.to_string())
///     }))
///     // Layers here can override the key...
///     // Then read from extensions
///     .layer(RateLimitLayer::new(config, FromExtensions))
///     .service(service);
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct FromExtensions;

impl<B> KeyStrategy<Request<B>> for FromExtensions {
    fn extract(&self, req: &Request<B>) -> Result<RateLimitKey, BoxError> {
        req.extensions()
            .get::<RateLimitKey>()
            .cloned()
            .ok_or_else(|| QosError::RateLimitKeyMissing.into())
    }
}

/// Strategy that extracts the client IP from the `X-Forwarded-For` header.
///
/// Uses the rightmost (most recently added) IP address, which is typically the most trustworthy
/// when your infrastructure adds entries to this header.
///
/// # Example
/// ```rust
/// use tower::ServiceBuilder;
/// use apollo_qos::rate_limit::{RateLimitConfig, RateLimitLayer};
/// use apollo_qos::rate_limit::strategy::ByForwardedIp;
///
/// let config: RateLimitConfig = apollo_configuration::parse_yaml(r#"
///     period: 1s
///     limit: 10
/// "#, &Default::default()).expect("valid config");
///
/// let service = tower::service_fn(async |_req: http::Request<()>| {
///     Ok::<_, tower::BoxError>(http::Response::new("ok".to_string()))
/// });
///
/// let service = ServiceBuilder::new()
///     .layer(RateLimitLayer::new(config, ByForwardedIp))
///     .service(service);
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct ByForwardedIp;

impl<B> KeyStrategy<Request<B>> for ByForwardedIp {
    fn extract(&self, req: &Request<B>) -> Result<RateLimitKey, BoxError> {
        client_ip::rightmost_x_forwarded_for(req.headers())
            .map(|ip| ip.to_string().into())
            .map_err(|_| QosError::RateLimitKeyMissing.into())
    }
}

/// Strategy that extracts the key using a custom function.
///
/// This allows defining inline key extraction logic without implementing the [`KeyStrategy`] trait.
/// The function is generic over the request type, making this strategy work with any protocol.
///
/// # Example
/// ```rust
/// use tower::ServiceBuilder;
/// use apollo_qos::rate_limit::{RateLimitConfig, RateLimitLayer};
/// use apollo_qos::rate_limit::strategy::KeyFn;
///
/// let config: RateLimitConfig = apollo_configuration::parse_yaml(r#"
///     period: 1s
///     limit: 10
/// "#, &Default::default()).expect("valid config");
///
/// let service = tower::service_fn(async |_req: http::Request<()>| {
///     Ok::<_, tower::BoxError>(http::Response::new("ok".to_string()))
/// });
///
/// // Key by a custom header
/// let service = ServiceBuilder::new()
///     .layer(RateLimitLayer::new(config, KeyFn::new(|req: &http::Request<()>| {
///         req.headers()
///             .get("X-Api-Key")
///             .and_then(|v| v.to_str().ok())
///             .map(|s| s.to_string())
///             .ok_or_else(|| tower::BoxError::from("Missing API key"))
///     })))
///     .service(service);
/// ```
pub struct KeyFn<F> {
    f: Arc<F>,
}

impl<F> Clone for KeyFn<F> {
    fn clone(&self) -> Self {
        Self { f: self.f.clone() }
    }
}

impl<F> KeyFn<F> {
    /// Create a new key extraction strategy from a function.
    ///
    /// The function receives a reference to the request and should return the key to use for rate
    /// limiting, or an error if the key cannot be extracted.
    pub fn new(f: F) -> Self {
        Self { f: Arc::new(f) }
    }
}

impl<F, Req, K, E> KeyStrategy<Req> for KeyFn<F>
where
    F: Fn(&Req) -> Result<K, E> + Send + Sync + 'static,
    K: Into<RateLimitKey>,
    E: Into<BoxError>,
{
    fn extract(&self, req: &Req) -> Result<RateLimitKey, BoxError> {
        (self.f)(req).map(Into::into).map_err(Into::into)
    }
}
