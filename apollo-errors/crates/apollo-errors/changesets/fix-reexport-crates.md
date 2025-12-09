---
type: fix
description: remove implicit dependencies from derive macro
---

The `#[derive(apollo_errors::Error)]` macro previously produced output that relied on the `linkme` and `serde_json` crates. Users had to install those crates even if they were not using them directly.

Now, the only crates that are required to use apollo-errors are `apollo-errors` and `apollo-errors-core`:

```toml
[dependencies]
apollo-errors = "0.0.2"
apollo-errors-core = "0.0.2"
```
