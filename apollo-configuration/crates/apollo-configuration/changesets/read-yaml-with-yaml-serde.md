---
type: refactor!
description: report all YAML syntax errors as `ConfigError::ParseError`
---

apollo-configuration now reads YAML with `yaml_serde`, rather than the unmaintained
`serde_yaml`. This changes the error type exposed in `ConfigError::ParseError`.

A configuration file that starts with a byte order mark and then a comment now loads. It used to
fail with "mapping values are not allowed in this context".

Most errors found while reading values now carry a copy of the document with secret values shown
as `[REDACTED]`, so when the error has a known position, its miette report can show a snippet.
Most YAML syntax errors, a mapping that repeats a key and a file with more than one document still
carry no copy.

`ConfigError::ParseError` now holds an `apollo_configuration::YamlReadError` instead of a
`serde_yaml::Error`, and `ConfigError::ParseError2` is gone: it is merged into `ParseError`.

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
instead. The label is a byte offset into the diagnostic's source code: the copy of the document
with secrets hidden for errors that carry one, the original document for errors without one.
