//! Hickory-DNS backed resolver for [`HttpConnector`][hyper_util::client::legacy::connect::HttpConnector].

use std::collections::HashMap;
use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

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
                ttl_cache: Mutex::new(HashMap::new()),
                lookup_duration,
            }),
        })
    }

    /// Returns the cached TTL for `host` from the last successful lookup.
    #[allow(dead_code)]
    pub(crate) fn cached_ttl(&self, host: &str) -> Option<Duration> {
        self.inner.ttl_cache.lock().unwrap().get(host).copied()
    }

    #[cfg(test)]
    fn from_resolver(resolver: TokioResolver) -> Self {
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
                ttl_cache: Mutex::new(HashMap::new()),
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
mod tests {
    use std::net::Ipv4Addr;
    use std::str::FromStr as _;
    use std::sync::Arc;

    use apollo_opentelemetry_test::{TelemetryContext, assert_metric};
    use hickory_resolver::Hosts;
    use hickory_resolver::TokioResolver;
    use hickory_resolver::config::{LookupIpStrategy, ResolverConfig};
    use hickory_resolver::lookup::Lookup;
    use hickory_resolver::net::runtime::TokioRuntimeProvider;
    use hickory_resolver::proto::op::Query;
    use hickory_resolver::proto::rr::{Name, RData, RecordType};
    use hyper_util::client::legacy::connect::dns::Name as HyperName;
    use tower::Service as _;

    use super::{DnsConfig, HickoryResolver, ResolutionStrategy};

    /// Builds a [`TokioResolver`] that resolves `host` to `addr` from an in-memory
    /// table without making any network calls. Any other hostname fails immediately.
    fn stub_resolver(host: &str, addr: Ipv4Addr) -> TokioResolver {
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
    fn empty_resolver() -> TokioResolver {
        TokioResolver::builder_with_config(
            ResolverConfig::from_parts(None, vec![], vec![]),
            TokioRuntimeProvider::default(),
        )
        .build()
        .unwrap()
    }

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
    async fn live_resolver_returns_addresses_and_caches_ttl() {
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
            resolver.cached_ttl("example.com").is_some(),
            "TTL should be cached after a successful lookup"
        );
    }
}
