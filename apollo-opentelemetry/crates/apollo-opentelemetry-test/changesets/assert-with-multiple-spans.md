---
type: fix
description: fix `assert_span!` when multiple spans have the same name
---

Previously, `assert_span!` would only check the attributes and kind of the _first_ span with a matching name.
If multiple spans with the same name but different attributes were emitted, only one could be asserted against.

Now, `assert_span!` will pass if _any_ span passes the constraints.
