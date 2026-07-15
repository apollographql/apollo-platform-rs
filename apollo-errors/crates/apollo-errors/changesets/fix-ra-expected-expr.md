---
type: fix
description: derive(Error) no longer causes rust-analyzer "expected expression" diagnostics
---

`#[derive(Error)]` on an enum no longer causes rust-analyzer to report spurious "expected expression" diagnostics on every variant.
