---
type: fix
description: render a configuration error as the message alone when there is no document behind it
---

A CORS configuration checked without a YAML document behind it — one a host deserialized through
its own configuration system, or assembled in code — reports its errors as messages alone. They
previously drew a caret at the start of a document that was not there.
