//! Hickory-DNS backed resolver for [`HttpConnector`][hyper_util::client::legacy::connect::HttpConnector].

use std::collections::HashMap;
use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use hickory_resolver::TokioResolver;
use hickory_resolver::config::LookupIpStrategy;
use hickory_resolver::net::NetError;
use hyper_util::client::legacy::connect::dns::Name;
use tower::BoxError;
use tower::Service;

use crate::config::{DnsConfig, ResolutionStrategy};

/// DNS resolver for [`HttpConnector`][hyper_util::client::legacy::connect::HttpConnector].
#[derive(Clone)]
pub(crate) struct HickoryResolver {
    inner: Arc<HickoryResolverInner>,
}

struct HickoryResolverInner {
    resolver: TokioResolver,
    /// Minimum TTL from the last successful lookup per hostname.
    /// Updated on each lookup; read by connection recycling when scheduling
    /// re-resolution checks.
    #[allow(dead_code)]
    ttl_cache: Mutex<HashMap<String, Duration>>,
}

impl HickoryResolver {
    /// Builds a resolver from system DNS configuration.
    ///
    /// # Errors
    ///
    /// Returns an error if the system DNS configuration cannot be read.
    pub(crate) fn new(config: &DnsConfig) -> Result<Self, NetError> {
        let mut builder = TokioResolver::builder_tokio()?;
        builder.options_mut().ip_strategy = config.resolution_strategy.into();
        let resolver = builder.build()?;
        Ok(Self {
            inner: Arc::new(HickoryResolverInner {
                resolver,
                ttl_cache: Mutex::new(HashMap::new()),
            }),
        })
    }

    /// Returns the cached TTL for `host` from the last successful lookup.
    #[allow(dead_code)]
    pub(crate) fn cached_ttl(&self, host: &str) -> Option<Duration> {
        self.inner.ttl_cache.lock().unwrap().get(host).copied()
    }
}

impl Service<Name> for HickoryResolver {
    type Response = std::vec::IntoIter<SocketAddr>;
    type Error = BoxError;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, BoxError>> + Send>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), BoxError>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, name: Name) -> Self::Future {
        let inner = self.inner.clone();
        Box::pin(async move {
            let host = name.as_str();
            let lookup = inner.resolver.lookup_ip(host).await?;

            let ttl = lookup
                .valid_until()
                .checked_duration_since(Instant::now())
                .unwrap_or(Duration::ZERO);
            inner.ttl_cache.lock().unwrap().insert(host.to_owned(), ttl);

            let addrs: Vec<SocketAddr> = lookup
                .iter()
                .map(|ip| SocketAddr::from((ip, 0u16)))
                .collect();
            Ok(addrs.into_iter())
        })
    }
}

impl From<ResolutionStrategy> for LookupIpStrategy {
    fn from(s: ResolutionStrategy) -> Self {
        match s {
            ResolutionStrategy::Auto => Self::Ipv4AndIpv6,
            ResolutionStrategy::Ipv4Only => Self::Ipv4Only,
            ResolutionStrategy::Ipv6Only => Self::Ipv6Only,
            ResolutionStrategy::Ipv4ThenIpv6 => Self::Ipv4thenIpv6,
            ResolutionStrategy::Ipv6ThenIpv4 => Self::Ipv6thenIpv4,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr as _;

    use hickory_resolver::config::LookupIpStrategy;
    use hyper_util::client::legacy::connect::dns::Name;
    use tower::Service as _;

    use super::{DnsConfig, HickoryResolver, ResolutionStrategy};

    #[test]
    fn auto_maps_to_ipv4_and_ipv6() {
        assert_eq!(
            LookupIpStrategy::from(ResolutionStrategy::Auto),
            LookupIpStrategy::Ipv4AndIpv6,
        );
    }

    #[test]
    fn ipv4_only_maps_to_hickory_ipv4_only() {
        assert_eq!(
            LookupIpStrategy::from(ResolutionStrategy::Ipv4Only),
            LookupIpStrategy::Ipv4Only,
        );
    }

    #[test]
    fn ipv6_only_maps_to_hickory_ipv6_only() {
        assert_eq!(
            LookupIpStrategy::from(ResolutionStrategy::Ipv6Only),
            LookupIpStrategy::Ipv6Only,
        );
    }

    #[test]
    fn ipv4_then_ipv6_maps_to_hickory_ipv4_then_ipv6() {
        assert_eq!(
            LookupIpStrategy::from(ResolutionStrategy::Ipv4ThenIpv6),
            LookupIpStrategy::Ipv4thenIpv6,
        );
    }

    #[test]
    fn ipv6_then_ipv4_maps_to_hickory_ipv6_then_ipv4() {
        assert_eq!(
            LookupIpStrategy::from(ResolutionStrategy::Ipv6ThenIpv4),
            LookupIpStrategy::Ipv6thenIpv4,
        );
    }

    #[tokio::test]
    async fn resolver_returns_addresses_and_caches_ttl() {
        let mut resolver =
            HickoryResolver::new(&DnsConfig::default()).expect("resolver builds from system DNS");

        let addrs: Vec<_> = resolver
            .call(Name::from_str("example.com").unwrap())
            .await
            .expect("example.com resolves")
            .collect();

        assert!(
            !addrs.is_empty(),
            "expected at least one address for example.com"
        );
        assert!(
            resolver.cached_ttl("example.com").is_some(),
            "TTL should be cached after a successful lookup"
        );
    }
}
