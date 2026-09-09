# Changelog

All notable changes to **apollo-redaction** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.1]

### 🐛 Bug Fixes

#### annotate Redacted fields in the generated JSON Schema, so consumers can identify secret paths before a typed value exists ([#540](https://github.com/apollographql/apollo-platform-rs/pull/540)) by @BrynCooke

A `Redacted<T>` field used to generate exactly the schema `T` does, which made it indistinguishable from a plain `T`. For:

```rust
#[configuration]
struct ApiConfig {
    api_key: Redacted<String>,
}
```

the generated schema was:

```json
{ "properties": { "api_key": { "type": "string" } } }
```

and is now:

```json
{ "properties": { "api_key": { "type": "string", "x-apollo-secret": true } } }
```

`Redacted<T, R>` also gets its own schema definition rather than reusing `T`'s, so a type used both redacted and plain in the same configuration produces two distinct schemas instead of one shared one that would carry the annotation to both.

The annotation is what lets anything running *before* deserialization tell that a value is meant to be secret — schema validation and diagnostic rendering both work on the untyped document, where no `Redacted<T>` exists yet to ask. `apollo-configuration` uses it to keep secrets out of parse errors.

`serde_json` becomes a dependency of the `schemars` feature, needed to build the annotation.



## [0.3.0]

### 🔧 Other Changes

#### relicense under MIT ([#523](https://github.com/apollographql/apollo-platform-rs/pull/523)) by @SharkBaitDLS

This crate is now licensed under MIT instead of the Elastic License 2.0.



## [0.2.0]

### ✨ Features

#### add UrlPasswordRedactor strategy ([#387](https://github.com/apollographql/apollo-platform-rs/pull/387)) by @BrynCooke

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



## [0.1.0]

### ✨ Features

#### implement `FromStr` for `Redacted<T>` ([#365](https://github.com/apollographql/apollo-platform-rs/pull/365)) by @goto-bus-stop

`Redacted<T>` can now be parsed from a string if the underlying type `T` implements `FromStr`.



## [0.0.3]

### Fixes

#### prevent value leakage in deserialization error messages ([#223](https://github.com/apollographql/apollo-platform-rs/pull/223)) by @BrynCooke

When deserializing a `Redacted<T>` value fails, the error message now only states `failed to parse 'X'`. This ensures no leakage of sensitive data in error messages.



## [0.0.1]

Initial release
