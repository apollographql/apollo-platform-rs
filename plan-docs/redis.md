# apollo-redis-client in Router

apollo-redis-client is an OTel semantic conventions-enabled Redis client. Using it we can improve observability of Redis connections and operations in the router. It also relies on the pseudo-official, actively maintained `redis-rs` crate over the mostly abandoned `fred` crate.

The configuration shape of apollo-redis-client differs a bit from the one in the Router. An initial land could translate the configuration formats, as the code for that already mostly exists in the Router (to derive the configuration for Fred).

---

## apollo-redis-client: custom TLS authentication

The router supports custom certificates and mutual TLS authentication (mTLS) for Redis. We should support this in apollo-redis-client. We can use `build_with_tls`: https://docs.rs/redis/latest/redis/struct.Client.html#method.build_with_tls

Add configuration akin to apollo-http-client:
```yaml
ca: ${file:./path/to/ca.crt}
client_authentication:
  certificate_chain: ${file:./path/to/ca.pem}
  key: ${file:./path/to/key.pem}
```

This corresponds to redis-rs:

```rust
TlsCertificates {
    root_cert: $config.ca,
    client_tls: ClientTlsConfig {
        client_cert: $config.client_authentication.certificate_chain,
        client_key: $config.client_authentication.key,
    },
}
```

---

## apollo-redis-client: Redis Sentinel support

apollo-redis-client doesn't support Redis Sentinel yet, which the Router does. redis-rs ships with a Redis Sentinel client implementation and it is most likely not difficult to adopt. We need to:

- add a configuration option
```yaml
sentinel:
  # config properties TBD
```

- Add the [`redis::sentinel::SentinelClient`](https://docs.rs/redis/latest/redis/sentinel/struct.SentinelClient.html) to `RedisClientKind` and fill in the rest guided by the compiler

- Add a test using redis sentinel in testcontainers, if at all possible?

---

## apollo-redis-client: Test for "Fred Safety" TDD cases

We've had several issues with connection handling in Fred, especially with replicas in Redis Cluster.

https://apollographql.atlassian.net/wiki/spaces/team085dfb3b853f4cf8ac7acc70b45e7530/pages/2254798851/TDD+Fred+Safety

We should add testing for these cases, if at all possible, eg. by doing our own mucking about with the Cluster topology at runtime or by having mock servers listening on TCP sockets like we've done in the `test_connection_timeout` test: https://github.com/apollographql/apollo-platform-rs/blob/ed3fe0a0fb6c0babe2f30633c9c482c61d989b41/apollo-redis-client/tests/integration.rs#L188
