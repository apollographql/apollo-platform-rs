---
type: feat
description: propagate #[cfg] attributes on enum variants to generated code
---

When using `#[cfg(...)]` attributes on enum variants, these are now correctly
propagated to all generated code.