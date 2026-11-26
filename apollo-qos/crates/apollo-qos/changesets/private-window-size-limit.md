---
type: refactor!
description: remove the public `MAX_WINDOW_SIZE` constant
---

`circuit_breaker::MAX_WINDOW_SIZE` is no longer public. The limit is unchanged: `window_size`
still accepts values up to `1000000`, and a larger value is still rejected with an error that
names the limit.

If your code used the constant, use the value instead:

```rust
// Before
let size = apollo_qos::circuit_breaker::MAX_WINDOW_SIZE;

// After
let size: u32 = 1_000_000;
```
