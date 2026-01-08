---
type: feat
description: propagate #[cfg] attributes to generated code
---

Fields with `#[cfg(...)]` attributes now have those attributes correctly
applied to all generated code, including Default implementations, Validate
implementations, and struct/enum destructuring patterns. This enables
feature-gated configuration fields to compile correctly when features are
disabled.