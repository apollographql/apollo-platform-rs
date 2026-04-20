# apollo-http-client in Router

apollo-http-client is an OTel semantic conventions-enabled HTTP client. Using it we can improve observability in subgraph/connector requests in the router, including lower-level details than are currently available, such as metrics on connection states independent of HTTP requests.

## apollo-http-client: support custom certificates

apollo-http-client uses rustls with the OS's native certificate store. The Router supports specifying certificate authorities globally and per-subgraph.

Add a configuration option:
```yaml
ca: ${file:./path/to/ca.crt}
```

When given, the client will use the given `.crt` instead of (or in addition to?) the native certificate store.

---

## apollo-http-client: mutual TLS authentication

apollo-http-client supports TLS authentication, which verifies the identity of the server. The router also supports mutual TLS authentication (mTLS) with subgraphs, allowing servers to verify the identity of the client.

Add configuration options:

```yaml
client_authentication:
  certificate_chain: ${file:./path/to/ca.pem}
  key: ${file:./path/to/key.pem}
```

When given, we will ???

---

## apollo-http-client: specify DNS resolution strategy

apollo-http-client uses the default hyper DNS resolver: `getaddrinfo`. The Router supports configuration of DNS resolution to indicate a preference for IPv6 or IPv4.

Background for Router supporting this: https://apollographql.atlassian.net/wiki/spaces/Router/pages/843644940/Ability+to+disable+DNS+resolution+for+IPv6

Add a configuration option:
```yaml
dns_resolution_strategy: ipv4_then_ipv6
# dns_resolution_strategy: ipv6_only
# dns_resolution_strategy: ipv4_only
# dns_resolution_strategy: ipv6_then_ipv4
# dns_resolution_strategy: ipv4_and_ipv6
```

If I may opine a bit: I'm not sure that this feature is justified by the original request. It was working around an error handling quirk in the underlying DNS library.

The second point in the document seems fair enough: we may be operating in an environment where IPv6 is simply unsupported, but DNS resolution could come up with an IPv6 address. Especially being able to disable IPv6 (or IPv4 if you're living in a bright future) seems like a useful piece.

---

## apollo-http-client: DNS resolution metrics

We can implement the `dns.lookup.duration` metric:

https://opentelemetry.io/docs/specs/semconv/dns/dns-metrics/

This can probably be done by wrapping the DNS resolution service. An example implementation of such a service is https://docs.rs/hyper-util/0.1.20/hyper_util/client/legacy/connect/dns/struct.GaiResolver.html#impl-Service%3CName%3E-for-GaiResolver.

Similarly to the telemetry wrappers in apollo-redis-client and apollo-http-client, this could be something along these lines:

```rust
struct WithDnsLookupTelemetry<S> {
    inner: S,
    metric: Arc<Histogram<f64>>,
}
impl<S> tower::Service<Name> for WithDnsLookupTelemetry<S> where S: tower::Service<Name> {
    type Error = S::Error;
    type Response = S::Response;
    type Future = DnsLookupDurationFuture<S::Future>;

    fn call(&mut self, request: Name) -> Self::Future {
        let guard = self.metric.record_duration_on_drop(...);
        DnsLookupDurationFuture::new(
            self.inner.call(request),
            guard,
        )
    }
}
```
