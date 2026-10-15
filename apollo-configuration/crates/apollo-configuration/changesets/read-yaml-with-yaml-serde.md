---
type: refactor!
description: read YAML with yaml_serde and report every syntax error as `ConfigError::ParseError`
---

apollo-configuration now reads YAML with `yaml_serde`, the maintained fork of `serde_yaml`, which
is no longer maintained. Documents read exactly as before: the same values, the same refusals and
the same error messages.

`ConfigError::ParseError` now holds a `YamlReadError` instead of a `serde_yaml::Error`, and
`ConfigError::ParseError2` is gone: the syntax errors it reported now arrive as `ParseError`.
`YamlReadError` keeps the message and the `apollo::configuration::parse` code, and its diagnostic
label marks where reading stopped when the error has a known position.

**Migration:** code that formats errors with miette or `Display` needs no change. Code that
matches on the variants changes as follows:

```rust
// Before
match error {
    ConfigError::ParseError { error } => report(error.to_string()),
    ConfigError::ParseError2 { error } => report(error.to_string()),
    _ => {}
}

// After
match error {
    ConfigError::ParseError(error) => report(error.to_string()),
    _ => {}
}
```

Code that read the position from `serde_yaml::Error::location` can use the diagnostic's label
instead; its offset is in bytes.
