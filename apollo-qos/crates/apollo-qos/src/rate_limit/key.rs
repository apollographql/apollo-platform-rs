//! Types related to rate limit keying.
//!
//! See the documentation for the [`RateLimitLayer`] type and the [`RateLimitKey::provide`]
//! function.
//!
//! [`RateLimitLayer`]: crate::rate_limit::RateLimitLayer

use crate::error::QosError;
use crate::response::ResponseFuture;
use http::Request;
use http::Response;
use std::fmt::Display;
use std::hash::Hash;
use std::sync::Arc;
use tower::BoxError;
use tower::Service;

type KeyFn<K, ReqBody> = Arc<dyn Fn(&Request<ReqBody>) -> Result<K, BoxError>>;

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
/// This is a cheaply cloneable wrapper around a string value.
///
/// [`RateLimitLayer`]: crate::rate_limit::RateLimitLayer
#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub struct RateLimitKey {
    value: Arc<str>,
}

impl<T> From<T> for RateLimitKey
where
    T: Into<Arc<str>>,
{
    fn from(value: T) -> Self {
        Self {
            value: value.into(),
        }
    }
}

impl RateLimitKey {
    /// Return the key value as a string.
    pub fn as_str(&self) -> &str {
        self.value.as_ref()
    }
}

impl AsRef<[u8]> for RateLimitKey {
    fn as_ref(&self) -> &[u8] {
        self.value.as_bytes()
    }
}

impl AsRef<str> for RateLimitKey {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Display for RateLimitKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", &self.value)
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
    ///     .layer(RateLimitLayer::new(config))
    ///     .service(service);
    /// ```
    pub fn provide<K, KeyErr, ReqBody>(
        key_fn: impl Fn(&Request<ReqBody>) -> Result<K, KeyErr> + 'static,
    ) -> ProvideRateLimitKeyLayer<ReqBody>
    where
        K: Into<Self>,
        KeyErr: Into<BoxError>,
    {
        let key_fn: KeyFn<_, _> =
            Arc::new(move |req| key_fn(req).map(Into::into).map_err(Into::into));

        ProvideRateLimitKeyLayer { key_fn }
    }
}

/// Layer that computes and stores a rate limit key before calling the inner service. See
/// [`RateLimitKey::provide`].
pub struct ProvideRateLimitKeyLayer<ReqBody> {
    key_fn: KeyFn<RateLimitKey, ReqBody>,
}

impl<S, ReqBody> tower::Layer<S> for ProvideRateLimitKeyLayer<ReqBody> {
    type Service = ProvideRateLimitKey<S, ReqBody>;

    fn layer(&self, inner: S) -> Self::Service {
        ProvideRateLimitKey {
            inner,
            key_fn: self.key_fn.clone(),
        }
    }
}

/// Service that computes and stores a rate limit key before calling the inner service. See
/// [`RateLimitKey::provide`].
#[derive(Clone)]
pub struct ProvideRateLimitKey<S, ReqBody> {
    inner: S,
    key_fn: KeyFn<RateLimitKey, ReqBody>,
}

impl<S, ReqBody, RespBody> Service<Request<ReqBody>> for ProvideRateLimitKey<S, ReqBody>
where
    S: Service<Request<ReqBody>, Response = Response<RespBody>>,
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
        match (self.key_fn)(&req) {
            Ok(key) => {
                req.extensions_mut().insert(key);
                ResponseFuture::inner(self.inner.call(req))
            }
            Err(err) => ResponseFuture::error(err),
        }
    }
}
