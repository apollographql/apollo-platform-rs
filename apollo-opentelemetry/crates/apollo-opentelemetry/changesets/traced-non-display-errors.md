---
type: fix
description: set an error span status for results whose error type doesn't implement Display
---

`#[traced]` functions and `span!` closures or async blocks that return a `Result` whose error
type doesn't implement `Display` now set the span status to `Error` on `Err`, without a
description. Previously such an `Err` left the span status unset, and a `#[traced]` function
whose body only returned `Ok(..)` failed to compile.

Errors that implement `Display` still use their message as the status description.
