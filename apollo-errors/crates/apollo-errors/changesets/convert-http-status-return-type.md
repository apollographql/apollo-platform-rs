---
type: feat
description: change http_status() return type from u16 to http::StatusCode
---

`Error::http_status()` now returns `http::StatusCode` instead of `u16`, removing
the need for callers to convert at every use site. Invalid `#[http_status(...)]`
values (outside the 100–999 range) are now rejected at derive macro expansion time with a compile error.
