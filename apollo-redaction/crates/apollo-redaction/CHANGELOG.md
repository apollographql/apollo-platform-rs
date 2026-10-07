# Changelog

All notable changes to **apollo-redaction** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.3]

### 🔧 Other Changes

#### require Rust 1.99 or newer ([#654](https://github.com/apollographql/apollo-platform-rs/pull/654)) by @rohan-b99

The crate now declares Rust 1.99 as its minimum supported Rust version. Cargo
reports the required version up front when an older toolchain tries to build it.



## [0.3.2]

### ✨ Features

#### implement `PartialEq` and `Eq` on redacted values ([#577](https://github.com/apollographql/apollo-platform-rs/pull/577)) by @goto-bus-stop

`Redacted<T, R>` now implements `PartialEq` and `Eq` if the `T` supports it.

Only the inner value is compared. The redaction strategy is not considered.



## [0.3.1]

### 🐛 Bug Fixes

#### identify secret fields in generated JSON Schemas ([#540](https://github.com/apollographql/apollo-platform-rs/pull/540)) by @BrynCooke

With the `schemars` feature, schemas for `Redacted<T>` include `x-apollo-secret: true`,
allowing consumers to identify secret values before deserialization. Ordinary uses
of `T` remain unmarked.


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
