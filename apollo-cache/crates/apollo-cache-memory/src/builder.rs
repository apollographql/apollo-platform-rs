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
    /// Repeated requests with the same hash bypass the inner service and return
    /// the cached response directly. The cache is shared across all clones of the
    /// resulting service.
    ///
    /// # Cache key correctness
    ///
    /// The cache key is derived by hashing the full request value. Every input the
    /// inner service uses must be part of the request type — if any input arrives
    /// out-of-band, the cache may return a stale response.
    ///
    /// # Example
    ///
    /// ```rust
    /// use apollo_cache_memory::{InMemoryConfig, ServiceBuilderExt as _};
    /// use std::convert::Infallible;
    /// use tower::ServiceBuilder;
    ///
    /// let config = InMemoryConfig {
    ///     name: "my_cache".to_string(),
    ///     limit: 512,
    /// };
    ///
    /// let _svc = ServiceBuilder::new()
    ///     .cache_in_memory::<String>(config)
    ///     .service(tower::service_fn(|req: u32| async move {
    ///         Ok::<String, Infallible>(req.to_string())
    ///     }));
    /// ```
    fn cache_in_memory<Res>(
        self,
        config: InMemoryConfig,
    ) -> ServiceBuilder<Stack<InMemoryCacheLayer<Res>, L>>;
}

impl<L> ServiceBuilderExt<L> for ServiceBuilder<L> {
    fn cache_in_memory<Res>(
        self,
        config: InMemoryConfig,
    ) -> ServiceBuilder<Stack<InMemoryCacheLayer<Res>, L>> {
        self.layer(InMemoryCacheLayer::new(config))
    }
}
