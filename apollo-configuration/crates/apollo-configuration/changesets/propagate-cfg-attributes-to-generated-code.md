---
type: feat
description: propagate #[cfg] attributes to generated code
---

Fields with `#[cfg(...)]` attributes are now supported. They previously would have generated code that did not compile.