use std::future::Future;

use crate::Cache;

/// Produces a [`Cache`] from configuration.
///
/// Implement this trait on a configuration struct so that `build` is the single point
/// where construction errors surface. Pass the built cache to
/// [`ServiceBuilderExt::cache`](crate::ServiceBuilderExt::cache).
///
/// # Example
///
/// ```rust
/// use apollo_cache::{Cache, CacheConfig};
/// use std::collections::HashMap;
/// use std::convert::Infallible;
/// use std::sync::{Arc, Mutex};
///
/// #[derive(Clone)]
/// struct MapCache {
///     store: Arc<Mutex<HashMap<u32, String>>>,
/// }
///
/// impl Cache for MapCache {
///     type Request = u32;
///     type Response = String;
///
///     async fn get(&self, request: &u32) -> Option<String> {
///         self.store.lock().unwrap().get(request).cloned()
///     }
///
///     async fn set(&self, request: &u32, response: String) {
///         self.store.lock().unwrap().insert(*request, response);
///     }
/// }
///
/// struct MapCacheConfig;
///
/// impl CacheConfig for MapCacheConfig {
///     type Cache = MapCache;
///     type Error = Infallible;
///
///     async fn build(self) -> Result<MapCache, Infallible> {
///         Ok(MapCache {
///             store: Arc::new(Mutex::new(HashMap::new())),
///         })
///     }
/// }
/// ```
pub trait CacheConfig {
    /// The cache backend this configuration produces.
    type Cache: Cache;

    /// The error returned when construction fails.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Builds the cache backend.
    ///
    /// # Errors
    ///
    /// Returns an error if the backend cannot be initialised (for example, a Redis connection
    /// that is configured with `required_to_start: true` but cannot reach the server).
    fn build(self) -> impl Future<Output = Result<Self::Cache, Self::Error>> + Send;
}
