use apollo_configuration::configuration;
use std::num::NonZeroUsize;

#[test]
fn fancy_default_expr() {
    #[configuration]
    /// In memory cache configuration
    struct InMemoryCacheConfig {
        /// Number of entries in the Least Recently Used cache
        #[config(default = NonZeroUsize::new(500).unwrap())]
        pub limit: NonZeroUsize,
    }

    let default = InMemoryCacheConfig::default();
    assert_eq!(default.limit.get(), 500);
}

#[test]
fn default_defaults() {
    #[configuration]
    /// In memory cache configuration
    struct InMemoryCacheConfig {
        pub limit: usize,
    }

    let default = InMemoryCacheConfig::default();
    assert_eq!(default.limit, 0);
}

#[test]
fn custom_default() {
    #[configuration]
    /// In memory cache configuration
    struct InMemoryCacheConfig {
        #[config(default = 10)]
        pub limit: usize,
    }

    let default = InMemoryCacheConfig::default();
    assert_eq!(default.limit, 10);
}
