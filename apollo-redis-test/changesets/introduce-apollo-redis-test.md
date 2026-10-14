---
type: feat
description: new crate apollo-redis-test — real Redis and Valkey servers as local processes for client tests
---

`apollo-redis-test` starts `redis-server` or `valkey-server` as a local process
so a test can break it on demand and watch how a Redis client reacts:

```rust
use apollo_redis_test::Standalone;

let topology = Standalone::start().await?;
let server = topology.server();
// Connect the client under test to server.url(), then:
server.freeze()?; // accepts connections, answers nothing
server.thaw()?;
server.kill();
server.restart().await?; // same port
server.client_pause(std::time::Duration::from_secs(2)).await?;
let reconnects = server.connections_received().await?;
let reads = server.calls("get").await?;
```

The server binary comes from `APOLLO_REDIS_TEST_SERVER`, otherwise from
`redis-server` or `valkey-server` on `PATH`. Each server binds its own free
port. It is killed when its topology is dropped, when the test panics, and when
the test process dies by any signal, including `SIGKILL`.
