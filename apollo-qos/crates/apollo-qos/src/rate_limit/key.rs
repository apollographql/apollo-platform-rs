//! Types related to rate limit keying.
//!
//! See the documentation for the [`RateLimitLayer`] type and the [`RateLimitKey::provide`]
//! function.
//!
//! [`RateLimitLayer`]: crate::rate_limit::RateLimitLayer

use crate::error::QosError;
use crate::response::ResponseFuture;
use http::Request;
use std::fmt::Display;
use std::hash::Hash;
use std::sync::Arc;
use tower::BoxError;
use tower::Service;

/// Internal trait for extracting keys. Users can provide custom key extraction as a closure,
/// not as a trait implementation.
pub(crate) trait ExtractKey<R> {
    fn extract(&self, input: &R) -> Result<RateLimitKey, BoxError>;
}

/// Type for extracting a rate limit key with a custom function. Not directly constructible, but
/// used through [`RateLimitLayer::with_key`] or [`RateLimitKey::provide`].
///
/// [`RateLimitLayer::with_key`]: crate::rate_limit::RateLimitLayer::with_key
#[derive(Clone)]
pub struct KeyFromFn<F>(pub(crate) F);

impl<R, K, E, F> ExtractKey<R> for KeyFromFn<F>
where
    K: Into<RateLimitKey>,
    E: Into<BoxError>,
    F: Fn(&R) -> Result<K, E>,
{
    fn extract(&self, input: &R) -> Result<RateLimitKey, BoxError> {
        (self.0)(input).map(Into::into).map_err(Into::into)
    }
}

/// Type for extracting a rate limit key from extensions. Not directly constructible, but used
/// through [`RateLimitLayer::new`].
///
/// [`RateLimitLayer::new`]: crate::rate_limit::RateLimitLayer::new
#[derive(Clone)]
pub struct KeyFromExtension;

impl<R> ExtractKey<Request<R>> for KeyFromExtension {
    fn extract(&self, input: &Request<R>) -> Result<RateLimitKey, BoxError> {
        input
            .extensions()
            .get::<RateLimitKey>()
            .cloned()
            .ok_or(QosError::RateLimitKeyMissing)
            .map_err(Into::into)
    }
}

/// A rate limiting key inside request extensions. This is how [`RateLimitLayer`] knows what to key
/// the rate limit by.
///
/// Keys are cheaply cloneable. Most requests should have a [`Key`](Self::Key) variant containing
/// the value to key the rate limit by (e.g. a client IP). Requests that should bypass rate
/// limiting entirely can use the [`Exempt`](Self::Exempt) variant.
///
/// [`RateLimitLayer`]: crate::rate_limit::RateLimitLayer
#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub enum RateLimitKey {
    /// A rate limiting key value. Requests with the same key share a rate limit bucket.
    Key(Arc<str>),
    /// Exempt this request from rate limiting. The request will always be passed through.
    Exempt,
}

impl From<String> for RateLimitKey {
    fn from(value: String) -> Self {
        Self::Key(value.into())
    }
}

impl From<&str> for RateLimitKey {
    fn from(value: &str) -> Self {
        Self::Key(value.into())
    }
}

impl From<Arc<str>> for RateLimitKey {
    fn from(value: Arc<str>) -> Self {
        Self::Key(value)
    }
}

impl<K: Into<RateLimitKey>> From<Option<K>> for RateLimitKey {
    fn from(value: Option<K>) -> Self {
        match value {
            Some(key) => key.into(),
            None => Self::Exempt,
        }
    }
}

impl RateLimitKey {
    /// Return the key value as a string, or `None` if the request is exempt.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Key(value) => Some(value.as_ref()),
            Self::Exempt => None,
        }
    }
}

impl Display for RateLimitKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Key(value) => write!(f, "{value}"),
            Self::Exempt => write!(f, "<exempt>"),
        }
    }
}

impl RateLimitKey {
    /// Returns a tower layer that stores a rate limit key on the request extensions, based on a
    /// custom key function.
    ///
    /// # Async
    /// This layer only supports synchronous key functions. If you need to do an asynchronous
    /// lookup, like fetching data about a user, you have two options:
    /// - Do asynchronous work separately in an earlier layer, and store the result in request extensions.
    ///   You can then retrieve the result in your key function.
    /// - Instead of using a key function, build your own asynchronous layer that stores
    ///   [`RateLimitKey`] in request extensions before calling the inner service.
    ///
    /// Be careful with doing asynchronous work to compute a key: key computation is not rate
    /// limited.
    ///
    /// # Errors
    /// When the key function returns an error, it's returned as an error from the tower service,
    /// not as an error _response_. Such errors can be turned into a response with
    /// [`apollo_errors::tower_http::ErrorLayer`]. It's recommended to use [`apollo_errors::Error`]
    /// for any errors you return.
    ///
    /// # Example
    /// ```rust
    /// use tower::ServiceBuilder;
    /// use apollo_qos::rate_limit::RateLimitConfig;
    /// use apollo_qos::rate_limit::RateLimitKey;
    /// use apollo_qos::rate_limit::RateLimitLayer;
    ///
    /// // Allow 10 requests per second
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
    ///     // Key by client IP as specified in the X-Forwarded-For header
    ///     .layer(RateLimitKey::provide(|req: &http::Request<()>| {
    ///         client_ip::rightmost_x_forwarded_for(req.headers())
    ///             .map(|ip| ip.to_string())
    ///     }))
    ///     // <- Here, you can insert any other layers that may override the rate limit key, such
    ///     //    as user extensibility layers.
    ///     .layer(RateLimitLayer::new("server", config))
    ///     .service(service);
    /// ```
    pub fn provide<F, K, KeyErr, ReqBody>(key_fn: F) -> ProvideRateLimitKeyLayer<KeyFromFn<F>>
    where
        K: Into<Self>,
        KeyErr: Into<BoxError>,
        F: Fn(&Request<ReqBody>) -> Result<K, KeyErr> + 'static,
    {
        ProvideRateLimitKeyLayer::new(KeyFromFn(key_fn))
    }
}

/// Layer that computes and stores a rate limit key before calling the inner service. See
/// [`RateLimitKey::provide`].
#[derive(Clone)]
pub struct ProvideRateLimitKeyLayer<K> {
    extractor: K,
}

impl<K> ProvideRateLimitKeyLayer<K> {
    pub(crate) fn new(extractor: K) -> Self {
        Self { extractor }
    }
}

impl<S, K> tower::Layer<S> for ProvideRateLimitKeyLayer<K>
where
    K: Clone,
{
    type Service = ProvideRateLimitKey<K, S>;

    fn layer(&self, inner: S) -> Self::Service {
        ProvideRateLimitKey {
            inner,
            extractor: self.extractor.clone(),
        }
    }
}

/// Service that computes and stores a rate limit key before calling the inner service. See
/// [`RateLimitKey::provide`].
#[derive(Clone)]
pub struct ProvideRateLimitKey<K, S> {
    extractor: K,
    inner: S,
}

impl<K, ReqBody, S> Service<Request<ReqBody>> for ProvideRateLimitKey<K, S>
where
    K: ExtractKey<Request<ReqBody>>,
    S: Service<Request<ReqBody>>,
    S::Error: Into<BoxError>,
{
    type Response = S::Response;
    type Error = BoxError;
    type Future = ResponseFuture<S::Future>;

    fn poll_ready(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx).map_err(Into::into)
    }

    fn call(&mut self, mut req: Request<ReqBody>) -> Self::Future {
        match self.extractor.extract(&req) {
            Ok(key) => {
                req.extensions_mut().insert(key);
                ResponseFuture::inner(self.inner.call(req))
            }
            Err(err) => ResponseFuture::error(err),
        }
    }
}
