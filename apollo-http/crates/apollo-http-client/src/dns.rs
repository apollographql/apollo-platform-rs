//! Hickory-DNS backed resolver for [`HttpConnector`][hyper_util::client::legacy::connect::HttpConnector].

use std::collections::{BTreeSet, HashMap};
use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Instant;

use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::metrics::HistogramExt;
use hickory_resolver::TokioResolver;
use hickory_resolver::config::LookupIpStrategy;
use hickory_resolver::net::{DnsError, NetError};
use hyper_util::client::legacy::connect::dns::Name;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Histogram;
use opentelemetry_semantic_conventions::attribute as semconv;
use opentelemetry_semantic_conventions::metric as metric_semconv;
use tower::BoxError;
use tower::Service;

use crate::config::{DnsConfig, ResolutionStrategy};

// Advisory bucket boundaries from the OTel DNS semantic conventions.
// See https://opentelemetry.io/docs/specs/semconv/dns/dns-metrics/
const DNS_LOOKUP_DURATION_BOUNDARIES: &[f64] = &[
    0.005, 0.01, 0.025, 0.05, 0.075, 0.1, 0.25, 0.5, 0.75, 1.0, 2.5, 5.0, 7.5, 10.0,
];

/// Parameters for DNS-driven connection eviction.
///
/// Pass to `new_sender` for a direct (non-proxy) host to enable re-resolution
/// after each DNS TTL expires, evicting the connection when the address set changes.
pub(crate) struct DnsEviction {
    pub(crate) resolver: HickoryResolver,
    /// Fixed re-resolution interval. When `None`, the DNS response TTL is used.
    pub(crate) ttl_override: Option<std::time::Duration>,
    pub(crate) hostname: String,
}

/// DNS resolver for [`HttpConnector`][hyper_util::client::legacy::connect::HttpConnector].
#[derive(Clone)]
pub(crate) struct HickoryResolver {
    inner: Arc<HickoryResolverInner>,
}

struct HickoryResolverInner {
    resolver: TokioResolver,
    /// Absolute expiry time of the DNS TTL from the last successful lookup per hostname.
    /// Set on each lookup; read by connection recycling to schedule re-resolution.
    resolution_cache: Mutex<HashMap<String, Instant>>,
    lookup_duration: Histogram<f64>,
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

        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());
        let lookup_duration = meter
            .f64_histogram(metric_semconv::DNS_LOOKUP_DURATION)
            .with_description("Measures the time taken to perform a DNS lookup.")
            .with_unit("s")
            .with_boundaries(DNS_LOOKUP_DURATION_BOUNDARIES.to_vec())
            .build();

        Ok(Self {
            inner: Arc::new(HickoryResolverInner {
                resolver,
                resolution_cache: Mutex::new(HashMap::new()),
                lookup_duration,
            }),
        })
    }

    /// Returns the cached TTL expiry time for `host` from the last successful lookup.
    pub(crate) fn cached_expiry(&self, host: &str) -> Option<Instant> {
        self.inner
            .resolution_cache
            .lock()
            .unwrap()
            .get(host)
            .copied()
    }

    /// Resolves `host` and returns the full set of A and AAAA addresses.
    ///
    /// Updates the TTL cache as a side effect. On success, the new expiry is
    /// readable via [`cached_expiry`][Self::cached_expiry].
    pub(crate) async fn lookup_addresses(&self, host: &str) -> Result<BTreeSet<IpAddr>, BoxError> {
        let result = self.inner.resolver.lookup_ip(host).await?;
        self.inner
            .resolution_cache
            .lock()
            .unwrap()
            .insert(host.to_owned(), result.valid_until());
        Ok(result.iter().collect())
    }

    #[cfg(test)]
    pub(crate) fn from_resolver(resolver: TokioResolver) -> Self {
        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());
        let lookup_duration = meter
            .f64_histogram(metric_semconv::DNS_LOOKUP_DURATION)
            .with_description("Measures the time taken to perform a DNS lookup.")
            .with_unit("s")
            .with_boundaries(DNS_LOOKUP_DURATION_BOUNDARIES.to_vec())
            .build();
        Self {
            inner: Arc::new(HickoryResolverInner {
                resolver,
                resolution_cache: Mutex::new(HashMap::new()),
                lookup_duration,
            }),
        }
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
            let mut timer =
                inner
                    .lookup_duration
                    .clone()
                    .record_duration_on_drop(vec![KeyValue::new(
                        semconv::DNS_QUESTION_NAME,
                        host.to_owned(),
                    )]);

            let lookup = match inner.resolver.lookup_ip(host).await {
                Ok(l) => l,
                Err(e) => {
                    timer.set(KeyValue::new(semconv::ERROR_TYPE, dns_error_type(&e)));
                    return Err(e.into());
                }
            };

            inner
                .resolution_cache
                .lock()
                .unwrap()
                .insert(host.to_owned(), lookup.valid_until());

            let addrs: Vec<SocketAddr> = lookup
                .iter()
                .map(|ip| SocketAddr::from((ip, 0u16)))
                .collect();
            Ok(addrs.into_iter())
        })
    }
}

fn dns_error_type(e: &NetError) -> &'static str {
    match e {
        NetError::Dns(DnsError::NoRecordsFound(_)) => "host_not_found",
        NetError::Timeout => "timed_out",
        _ => "_OTHER",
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
pub(crate) mod test_helpers {
    use std::net::Ipv4Addr;
    use std::sync::Arc;

    use hickory_resolver::Hosts;
    use hickory_resolver::TokioResolver;
    use hickory_resolver::config::ResolverConfig;
    use hickory_resolver::lookup::Lookup;
    use hickory_resolver::net::runtime::TokioRuntimeProvider;
    use hickory_resolver::proto::op::Query;
    use hickory_resolver::proto::rr::{Name, RData, RecordType};

    /// Builds a [`TokioResolver`] that resolves `host` to `addr` from an in-memory
    /// table without making any network calls. Any other hostname fails immediately.
    pub(crate) fn stub_resolver(host: &str, addr: Ipv4Addr) -> TokioResolver {
        let mut resolver = TokioResolver::builder_with_config(
            ResolverConfig::from_parts(None, vec![], vec![]),
            TokioRuntimeProvider::default(),
        )
        .build()
        .unwrap();

        let name = Name::from_ascii(format!("{host}.")).unwrap();
        let query = Query::query(name.clone(), RecordType::A);
        let lookup = Lookup::from_rdata(query, RData::from(addr));
        let mut hosts = Hosts::default();
        hosts.insert(name, RecordType::A, lookup);
        resolver.set_hosts(Arc::new(hosts));
        resolver
    }

    /// Builds a [`TokioResolver`] with no nameservers and an empty hosts table.
    /// Every lookup fails immediately.
    pub(crate) fn empty_resolver() -> TokioResolver {
        TokioResolver::builder_with_config(
            ResolverConfig::from_parts(None, vec![], vec![]),
            TokioRuntimeProvider::default(),
        )
        .build()
        .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;
    use std::str::FromStr as _;

    use apollo_opentelemetry_test::{TelemetryContext, assert_metric};
    use hickory_resolver::config::LookupIpStrategy;
    use hyper_util::client::legacy::connect::dns::Name as HyperName;
    use tower::Service as _;

    use super::test_helpers::{empty_resolver, stub_resolver};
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
    async fn successful_lookup_records_duration_without_error_type() {
        let ctx = TelemetryContext::new();
        let mut resolver =
            HickoryResolver::from_resolver(stub_resolver("stub-host", Ipv4Addr::LOCALHOST));

        resolver
            .call(HyperName::from_str("stub-host").unwrap())
            .await
            .expect("stub-host resolves");

        assert_metric!(
            ctx,
            "dns.lookup.duration",
            count: 1,
            "dns.question.name" = "stub-host",
            !"error.type",
        );

        resolver
            .call(HyperName::from_str("stub-host").unwrap())
            .await
            .expect("stub-host resolves");
        resolver
            .call(HyperName::from_str("stub-host").unwrap())
            .await
            .expect("stub-host resolves");
        assert_metric!(
            ctx,
            "dns.lookup.duration",
            count: 3,
            "dns.question.name" = "stub-host",
            !"error.type",
        );
    }

    #[tokio::test]
    async fn failed_lookup_records_duration_with_error_type() {
        let ctx = TelemetryContext::new();
        let mut resolver = HickoryResolver::from_resolver(empty_resolver());

        resolver
            .call(HyperName::from_str("unknown-host").unwrap())
            .await
            .expect_err("lookup should fail with no nameservers");

        assert_metric!(
            ctx,
            "dns.lookup.duration",
            count: 1,
            "dns.question.name" = "unknown-host",
            "error.type" = "_OTHER",
        );
    }

    // --- Live DNS tests (require network) ------------------------------------

    #[tokio::test]
    async fn live_resolver_returns_addresses_and_caches_expiry() {
        let mut resolver =
            HickoryResolver::new(&DnsConfig::default()).expect("resolver builds from system DNS");

        let addrs: Vec<_> = resolver
            .call(HyperName::from_str("example.com").unwrap())
            .await
            .expect("example.com resolves")
            .collect();

        assert!(
            !addrs.is_empty(),
            "expected at least one address for example.com"
        );
        assert!(
            resolver.cached_expiry("example.com").is_some(),
            "TTL expiry should be cached after a successful lookup"
        );
    }

    #[tokio::test]
    async fn lookup_addresses_returns_ip_set_and_caches_expiry() {
        let resolver =
            HickoryResolver::new(&DnsConfig::default()).expect("resolver builds from system DNS");

        let addrs = resolver
            .lookup_addresses("example.com")
            .await
            .expect("example.com resolves");

        assert!(
            !addrs.is_empty(),
            "expected at least one address for example.com"
        );
        assert!(
            resolver.cached_expiry("example.com").is_some(),
            "TTL expiry should be cached after lookup_addresses"
        );
    }

    #[tokio::test]
    async fn lookup_addresses_consistent_with_service_call() {
        let mut resolver =
            HickoryResolver::new(&DnsConfig::default()).expect("resolver builds from system DNS");

        let hyper_name = HyperName::from_str("example.com").unwrap();
        let via_service: std::collections::BTreeSet<std::net::IpAddr> = resolver
            .call(hyper_name)
            .await
            .expect("resolves")
            .map(|sa| sa.ip())
            .collect();

        let via_lookup = resolver
            .lookup_addresses("example.com")
            .await
            .expect("resolves");

        // Both paths query the same hickory cache, so the address sets must match.
        assert_eq!(via_service, via_lookup);
    }
}
