---
type: feat
description: implement `FromStr` for configuration types
---

The types provided by apollo-configuration now implement `FromStr` so you can more easily specify defaults:

```rust
use apollo_configuration::configuration;
use apollo_configuration::types::Duration;

#[configuration]
struct Config {
    #[config(default = "30s".parse().unwrap())]
     timeout: Duration,
}
```
