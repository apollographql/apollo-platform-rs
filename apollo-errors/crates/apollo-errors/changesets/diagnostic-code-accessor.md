---
type: feat
description: read the diagnostic code of a type-erased error
---

`apollo_errors::diagnostic_code` returns the code declared on a derived error's variant, such as
`config::invalid_port`, from a `&dyn Error`, including one inside a `Box` or `Arc`. A transparent
variant reports the code of the error it forwards to, and any other error returns `None`.

The code is always one compiled into the application, so it is safe to use as a bounded metric
attribute:

```rust
let code = apollo_errors::diagnostic_code(error.as_ref()).unwrap_or("_OTHER");
```
