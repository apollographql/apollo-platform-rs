use std::future::Future;
use std::hash::Hash;

/// A cache backend.
///
/// Implement this trait to provide a custom cache backend, then pass the result to
/// [`ServiceBuilderExt::cache`](crate::ServiceBuilderExt::cache).
///
/// Both operations are infallible from the caller's perspective: `get` returns `None` on
/// both a cache miss and a backend error; `set` discards errors silently. Backend
/// implementations should record errors in metrics before returning.
///
/// # Requirements
///
/// `Request` must implement [`Hash`], [`Eq`], and [`Clone`]. The cache key is derived from
/// the full request value, so the inner service can only observe data that is part of the
/// key — see the [crate-level documentation](crate) for why this matters.
///
/// `Response` must implement [`Clone`] so a copy can be stored while the original is
/// returned to the caller.
///
/// # Example
///
/// ```rust
/// use apollo_cache::Cache;
/// use std::collections::HashMap;
/// use std::future::Future;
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
/// ```
pub trait Cache: Send + Sync + 'static {
    /// The request type. Must be hashable so the cache can derive a key from it.
    type Request: Hash + Eq + Clone + Send + Sync + 'static;

    /// The response type. Must be cloneable so the cache can store a copy.
    type Response: Clone + Send + Sync + 'static;

    /// Returns the cached response, or `None` on a miss or backend error.
    fn get(
        &self,
        request: &Self::Request,
    ) -> impl Future<Output = Option<Self::Response>> + Send + '_;

    /// Stores the response. Errors are dropped; implementations should record them in metrics.
    fn set(
        &self,
        request: &Self::Request,
        response: Self::Response,
    ) -> impl Future<Output = ()> + Send + '_;
}
