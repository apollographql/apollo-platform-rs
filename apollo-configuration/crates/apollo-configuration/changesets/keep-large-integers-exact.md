---
type: fix
description: keep integers above i64::MAX exact
---

A YAML integer between `9223372036854775808` and `18446744073709551615` became a rounded
floating-point number, so a `u64` field could not receive it. Such integers now keep their exact
value.
