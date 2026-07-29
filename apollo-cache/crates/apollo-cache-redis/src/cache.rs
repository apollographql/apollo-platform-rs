use apollo_errors::Error as ApolloError;
use apollo_errors::miette;

/// A cache backend keyed by byte strings.
///
/// Implementations return `Ok(None)` for cache misses and `Err(_)` for backend failures
/// (network errors, timeouts, etc.). The tower layer treats both as misses when serving
/// requests, so implementations do not need to convert errors into misses themselves.
///
/// Configuration such as time-to-live, namespacing, and whether reads should refresh the
/// entry's TTL belongs to the implementation, not the trait. `get` and `set` operate on
/// raw bytes and apply whatever policy the backend was constructed with.
///
/// # Example
///
/// The example below wraps an async backend client, converting client errors into
/// [`Error::Backend`].
///
/// ```no_run
/// use apollo_cache_redis::{Cache, Error};
///
/// struct MyBackend {
///     name: String,
///     client: MyClient, // e.g. a connection pool
/// }
///
/// impl Cache for MyBackend {
///     fn name(&self) -> &str {
///         &self.name
///     }
///
///     async fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Error> {
///         self.client
///             .get(key)
///             .await
///             .map_err(|e| Error::Backend { message: e.to_string() })
///     }
///
///     async fn set(&self, key: &[u8], value: Vec<u8>) -> Result<(), Error> {
///         self.client
///             .set(key, value)
///             .await
///             .map_err(|e| Error::Backend { message: e.to_string() })
///     }
/// }
/// # struct MyClient;
/// # impl MyClient {
/// #     async fn get(&self, _: &[u8]) -> Result<Option<Vec<u8>>, std::io::Error> { unimplemented!() }
/// #     async fn set(&self, _: &[u8], _: Vec<u8>) -> Result<(), std::io::Error> { unimplemented!() }
/// # }
/// ```
pub trait Cache: Send + Sync + 'static {
    /// The cache name reported in telemetry (as the `cache.name` attribute).
    fn name(&self) -> &str;

    /// Fetch the value for `key`, or `None` if it is not present.
    fn get(&self, key: &[u8]) -> impl Future<Output = Result<Option<Vec<u8>>, Error>> + Send;

    /// Store `value` under `key`.
    fn set(&self, key: &[u8], value: Vec<u8>) -> impl Future<Output = Result<(), Error>> + Send;
}

/// Errors returned by a [`Cache`] implementation.
#[derive(Debug, ApolloError, miette::Diagnostic)]
#[non_exhaustive]
pub enum Error {
    /// The cache backend failed. The wrapped message describes the underlying cause.
    #[error("cache backend error: {message}")]
    #[diagnostic(code(apollo::cache::backend))]
    Backend {
        /// Human-readable description of the backend failure.
        message: String,
    },
}
