---
type: feat
description: add UrlPasswordRedactor strategy
---

A new redaction strategy that masks the password component of a URL while
preserving everything else (scheme, username, host, port, path, query). Use it
for proxy endpoints, database connection strings, and exporter URLs where the
host is operationally useful in logs but the password must not appear.

```rust
use apollo_redaction::Redacted;
use apollo_redaction::strategy::UrlPasswordRedactor;

pub struct ProxyConfig {
    pub url: Redacted<url::Url, UrlPasswordRedactor>,
}
```

Accepts any `T: AsRef<str>`, so it works with both `url::Url` and `String`.
URLs without a password are shown unchanged. Unparseable input produces
`[REDACTED: invalid URL]`.
