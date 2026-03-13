use apollo_configuration::{configuration, parse_yaml};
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

#[derive(PartialEq)]
#[configuration]
struct T {
    a: u8,
    c: bool,
    d: String,
}

#[test]
fn empty_yaml_string_parses_to_default() {
    assert_eq!(
        parse_yaml::<T>("", &Default::default()).unwrap(),
        T {
            a: 0,
            c: false,
            d: "".to_string()
        }
    );
}
