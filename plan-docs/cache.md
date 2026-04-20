# apollo-cache in Router

The Router has in-memory and Redis caches. These are used manually through the `CacheStorage` and `DeduplicatingCache` type.

In the Apollo Platform, we'll provide caching as various tower layers:
- `InMemoryCacheLayer`
- `RedisCacheLayer`

By combining tower layers, users can put together multi-tier caches naturally.

Note: the Router also uses multi-lookups for entities in Response Caching. A cache based on tower layers is not suitable for that. I suggest that it's a highly specific use case, and Router should use apollo-client-redis directly to implement it.

**Some scattered thoughts**:

- An important requirement of these layers is that the entire request type must be hashable. This prevents using `http::Request` because extensions cannot be hashed. This requirement provides a strong guarantee(?) that the cache key includes _all_ the information that the inner service depends on. The inner service can only access data that is part of the cache key! This should be documented _extremely clearly_, because it is also important that any _configuration_ passed to the inner service is part of the cache key. Application developers are responsible for this and I think we should push them to passing configuration in the request type for things that are cached, but alternatively we can provide a parameter to caching layers for extra static data to include in the key.
- We may be able to provide an escape hatch for custom cache keys (not based on hashing the whole request), but that is _very dangerous_ so we should resist it and find different ways to adapt to such use cases if they come up.
- There will not be the kind of cache introspection that enables planning warmup after a hot reload in the Router. The Router should build this feature as a layer around it if it is really that important :)

---

## apollo-cache: Shared reusable configuration for caching

The Apollo Platform caching solution will provide several strategies. We need shared reusable configuration for all strategies:

```yaml
redis:
    ttl: 5 min
in_memory:
    limit: 512 MiB
```

And possibly a tower layer that combines all our strategies in a sensible order.

```yaml
ServiceBuilder::new()
    .cache_everywhere(config)
    .service(service)
```

---

## apollo-cache-memory: an in-memory cache with a tower API

Using an off-the-shelf caching solution like `moka`, implement a tower layer that caches responses for a given request.

Configuration sketch:
```yaml
in_memory:
    limit: 512 # The number of cached responses to store?
    limit: 512MiB # The maximum size of responses to store, if we can compute this?
```

```rust
ServiceBuilder::new()
    .cache_in_memory(config)
    .service(service)
```

See the epic for further requirements on the layer.

Cache lookups should record a metric:
- `apollo.platform.cache.memory.lookup.duration`
  - `cache.status` (`hit`, `miss`)
  - (Or maybe it should have a general name and a `cache.type=memory` attribute)

Additionally, we can provide counters or gauges for the number of responses in the cache.

---

## apollo-cache-redis: a Redis-based cache with a tower API

On top of `apollo-client-redis`, provide a tower layer that caches responses for a given request.

Configuration sketch:
```yaml
redis:
    ttl: 5 min # clean up cached entries after this time
    namespace: router_cache # prefix for redis keys stored by this cache
    # + all apollo-client-redis options?
```

```rust
ServiceBuilder::new()
    .cache_redis(config)
    .service(service)
```

Cache lookups should record a metric:
- `apollo.platform.cache.redis.lookup.duration`
  - `cache.status` (`hit`, `miss`)

---

## router: Store the `Schema` in request types

Currently, the GraphQL Schema is passed into the Router's services at creation time. This means that service implementations rely on data that's not visible to tower layers. It also complicates our query plan caching code quite a bit...

Where we are dealing with HTTP requests, the Schema should be in request extensions.

For the query parsing and query planning services, the Schema should be part of the request object directly:
```rust
struct QueryPlanningRequest {
    operation: apollo_compiler::ExecutableDocument,
    schema: Arc<apollo_compiler::Schema>,
}
```

When we introduce the apollo-cache layers into the router, we can then hash the request like so:
```rust
impl Hash for QueryPlanningRequest {
    fn hash(&self, h: &mut Hash) {
        self.operation.hash(h);
        // Hash the pointer to the schema, as the whole object can be very big and is immutable
        self.schema.as_ptr().hash(h);
    }
}
```

We should also verify if there is any other data passed to the query parsing and query planning services this way.
