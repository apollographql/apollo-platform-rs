---
type: fix
description: include actual status in assert_span! errors
---

`assert_span!` now prints the actual span status when a status assertion fails, instead of just saying it's "wrong".
