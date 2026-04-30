---
type: feat!
description: render methods now accept &FormatConfig to control field name casing and error code format
---

- `to_json`, `to_graphql`, `to_html`, `to_text`, `to_debug`, and `to_jsonrpc` on
`Error`, `ErrorExt`, and `HeapErrorExt` now take `&FormatConfig`

- Updated all call sites by adding `&FormatConfig::default()` to preserve existing behavior.
