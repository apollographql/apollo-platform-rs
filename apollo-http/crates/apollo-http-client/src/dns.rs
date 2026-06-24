use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::net::ToSocketAddrs;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use hickory_resolver::TokioResolver;
use hickory_resolver::config::LookupIpStrategy;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::legacy::connect::dns::Name;
use tower::Service;

use crate::config::DnsResolutionStrategy;

/// Type alias for the TCP connector used throughout the HTTP client.
///
/// Replaces the default `HttpConnector` (which uses the OS resolver) with one
/// backed by Hickory DNS so that `dns_resolution_strategy` is honoured.
pub(crate) type TcpConnector = HttpConnector<AsyncHyperResolver>;

/// Hickory-backed DNS resolver that satisfies the `Service<Name>` contract
/// required by `hyper_util`'s `HttpConnector`.
#[derive(Debug, Clone)]
pub(crate) struct AsyncHyperResolver(Arc<TokioResolver>);

impl AsyncHyperResolver {
    pub(crate) fn new(strategy: DnsResolutionStrategy) -> Result<Self, io::Error> {
        let mut builder =
            TokioResolver::builder_tokio().map_err(io::Error::other)?;
        builder.options_mut().ip_strategy = strategy.into();
        Ok(Self(Arc::new(builder.build())))
    }
}

impl Service<Name> for AsyncHyperResolver {
    type Response = std::vec::IntoIter<SocketAddr>;
    type Error = io::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, name: Name) -> Self::Future {
        let resolver = self.0.clone();
        Box::pin(async move {
            Ok(resolver
                .lookup_ip(name.as_str())
                .await
                .map_err(io::Error::other)?
                .iter()
                .map(|addr| (addr, 0_u16).to_socket_addrs())
                .try_fold(Vec::new(), |mut acc, s| {
                    acc.extend(s?);
                    Ok::<_, io::Error>(acc)
                })?
                .into_iter())
        })
    }
}

impl From<DnsResolutionStrategy> for LookupIpStrategy {
    fn from(s: DnsResolutionStrategy) -> Self {
        match s {
            DnsResolutionStrategy::Ipv4Only => Self::Ipv4Only,
            DnsResolutionStrategy::Ipv6Only => Self::Ipv6Only,
            DnsResolutionStrategy::Ipv4AndIpv6 => Self::Ipv4AndIpv6,
            DnsResolutionStrategy::Ipv6ThenIpv4 => Self::Ipv6thenIpv4,
            DnsResolutionStrategy::Ipv4ThenIpv6 => Self::Ipv4thenIpv6,
        }
    }
}

/// Builds a [`TcpConnector`] backed by a Hickory DNS resolver configured with `strategy`.
///
/// # Errors
///
/// Returns an error if the system DNS configuration cannot be read.
pub(crate) fn new_connector(strategy: DnsResolutionStrategy) -> Result<TcpConnector, io::Error> {
    AsyncHyperResolver::new(strategy).map(HttpConnector::new_with_resolver)
}

#[cfg(test)]
mod tests {
    use hickory_resolver::config::LookupIpStrategy;

    use super::*;

    #[test]
    fn ipv4_only_maps_to_hickory_ipv4_only() {
        assert_eq!(
            LookupIpStrategy::from(DnsResolutionStrategy::Ipv4Only),
            LookupIpStrategy::Ipv4Only,
        );
    }

    #[test]
    fn ipv6_only_maps_to_hickory_ipv6_only() {
        assert_eq!(
            LookupIpStrategy::from(DnsResolutionStrategy::Ipv6Only),
            LookupIpStrategy::Ipv6Only,
        );
    }

    #[test]
    fn ipv4_and_ipv6_maps_to_hickory_ipv4_and_ipv6() {
        assert_eq!(
            LookupIpStrategy::from(DnsResolutionStrategy::Ipv4AndIpv6),
            LookupIpStrategy::Ipv4AndIpv6,
        );
    }

    #[test]
    fn ipv6_then_ipv4_maps_to_hickory_ipv6_then_ipv4() {
        assert_eq!(
            LookupIpStrategy::from(DnsResolutionStrategy::Ipv6ThenIpv4),
            LookupIpStrategy::Ipv6thenIpv4,
        );
    }

    #[test]
    fn ipv4_then_ipv6_maps_to_hickory_ipv4_then_ipv6() {
        assert_eq!(
            LookupIpStrategy::from(DnsResolutionStrategy::Ipv4ThenIpv6),
            LookupIpStrategy::Ipv4thenIpv6,
        );
    }
}
