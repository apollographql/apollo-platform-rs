use std::hash::Hash;

use tower::ServiceBuilder;
use tower::layer::util::Stack;

use crate::InMemoryConfig;
use crate::layer::InMemoryCacheLayer;

mod private {
    pub trait Sealed {}
    impl<L> Sealed for tower::ServiceBuilder<L> {}
}

/// Extension methods on [`tower::ServiceBuilder`].
///
/// This trait is sealed; downstream crates cannot implement it.
pub trait ServiceBuilderExt<L>: private::Sealed {
    /// Wrap the inner service with an in-memory TinyLFU cache.
    ///
    /// Repeated identical requests bypass the inner service and return
    /// the cached response directly. The cache is shared across all services
    /// produced by the layer. `Req` and `Res` are inferred from the inner service
    /// in most contexts; annotate the binding when the compiler needs help.
    ///
    /// On a cache miss, `Req` is cloned as the cache key and `Res` is cloned
    /// to store while returning to the caller.
    ///
    /// # Cache key correctness
    ///
    /// Hash the full request value — every input the inner service reads must be part
    /// of the request type. See the [crate documentation](crate#cache-key-correctness)
    /// for details.
    ///
    /// # Example
    ///
    /// ```rust
    /// # tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(async {
    /// use apollo_cache_memory::{InMemoryConfig, InMemoryCacheService, ServiceBuilderExt as _};
    /// use std::convert::Infallible;
    /// use tower::ServiceBuilder;
    ///
    /// let config = InMemoryConfig::<1024> { limit: None };
    ///
    /// let _svc: InMemoryCacheService<_, u32, String> = ServiceBuilder::new()
    ///     .cache_in_memory("my_cache", config)
    ///     .service(tower::service_fn(|req: u32| async move {
    ///         Ok::<String, Infallible>(req.to_string())
    ///     }));
    /// # });
    /// ```
    fn cache_in_memory<Req, Res, const DEFAULT_LIMIT: u64>(
        self,
        name: impl Into<String>,
        config: InMemoryConfig<DEFAULT_LIMIT>,
    ) -> ServiceBuilder<Stack<InMemoryCacheLayer<Req, Res>, L>>
    where
        Req: Hash + Eq + Send + Sync + 'static,
        Res: Clone + Send + Sync + 'static;
}

impl<L> ServiceBuilderExt<L> for ServiceBuilder<L> {
    fn cache_in_memory<Req, Res, const DEFAULT_LIMIT: u64>(
        self,
        name: impl Into<String>,
        config: InMemoryConfig<DEFAULT_LIMIT>,
    ) -> ServiceBuilder<Stack<InMemoryCacheLayer<Req, Res>, L>>
    where
        Req: Hash + Eq + Send + Sync + 'static,
        Res: Clone + Send + Sync + 'static,
    {
        self.layer(InMemoryCacheLayer::new(name, config))
    }
}
