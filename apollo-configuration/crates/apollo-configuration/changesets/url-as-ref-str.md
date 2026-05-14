---
type: feat
description: impl `AsRef<str>` for `Url`
---

Mirrors the impl on the underlying `url::Url`, allowing `Url` values to be passed
to APIs that accept `&str` borrows (for example, redaction strategies bounded on
`T: AsRef<str>`).
