---
type: fix
description: mark OTLP exporter header values as secret in the generated schema, so a header parse error no longer prints the header value in a diagnostic
---

The OTLP exporter's `headers_list` value is now marked secret in the generated JSON Schema. An invalid entry (a missing `=`, an empty name, an invalid header name or value) previously showed the raw header text in the diagnostic snippet; it now shows `[REDACTED]`, since a header value commonly carries a credential (e.g. an API key).
