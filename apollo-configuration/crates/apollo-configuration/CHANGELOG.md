# Changelog

All notable changes to **apollo-configuration** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.5.0]

### 🔧 Other Changes

#### relicense under MIT ([#523](https://github.com/apollographql/apollo-platform-rs/pull/523)) by @SharkBaitDLS

This crate, along with `apollo-configuration-macros`, is now licensed under MIT
instead of the Elastic License 2.0.



## [0.4.0]

### ✨ Features

#### impl `AsRef<str>` for `Url` ([#386](https://github.com/apollographql/apollo-platform-rs/pull/386)) by @BrynCooke

Mirrors the impl on the underlying `url::Url`, allowing `Url` values to be passed
to APIs that accept `&str` borrows (for example, redaction strategies bounded on
`T: AsRef<str>`).



## [0.3.0]

### ✨ Features

#### implement `FromStr` for configuration types ([#365](https://github.com/apollographql/apollo-platform-rs/pull/365)) by @goto-bus-stop

The types provided by apollo-configuration now implement `FromStr` so you can more easily specify defaults:

```rust
use apollo_configuration::configuration;
use apollo_configuration::types::Duration;

#[configuration]
struct Config {
    #[config(default = "30s".parse().unwrap())]
     timeout: Duration,
}
```



## [0.2.0]

### 💥 Breaking Changes

#### Report error location when value fails to deserialize ([#325](https://github.com/apollographql/apollo-platform-rs/pull/325)) by @BrynCooke

One of the error cases when parsing a YAML configuration is a failure to deserialize a field value
with `serde`. Unlike other error cases, this previously reported an error without location
information. Now serde deserialization errors also point to the location in the YAML source where
the offending value was found.

**Breaking**: the shape of the `ConfigError` enum has changed.


### ✨ Features

#### implement `PartialEq<str>` for `HeaderName` and `Method` ([#325](https://github.com/apollographql/apollo-platform-rs/pull/325)) by @BrynCooke


### 🐛 Bug Fixes

#### fix panic when reading an empty document ([#325](https://github.com/apollographql/apollo-platform-rs/pull/325)) by @BrynCooke

Previously, providing the empty string to `parse_yaml` caused a panic.
Now it parses as an empty document and returns the default configuration values if possible, or validation errors if the configuration has required fields.



## [0.1.0]

### ✨ Features

#### add gRPC metadata types for configuration ([#241](https://github.com/apollographql/apollo-platform-rs/pull/241)) by @BrynCooke

Adds `MetadataKey` and `MetadataValue` types that wrap tonic's gRPC metadata
types with serde and JSON schema support.

Available behind the `grpc` feature flag (enabled by default).

#### add newtypes for common configuration types ([#222](https://github.com/apollographql/apollo-platform-rs/pull/222)) by @BrynCooke

Introduces the `apollo_configuration::types` module, providing wrappers for several common types:

- `Duration` - wraps `std::time::Duration` with a human-readable duration format (e.g., "30s", "5m", "1h30m")
- `Url` - wraps `url::Url`
- `Regex` - wraps `regex::Regex`
- `HeaderName`, `HeaderValue`, `Method`, `Uri` - wrap `http` types
- `IpAddr`, `Ipv4Addr`, `Ipv6Addr` - wrap `std` IP address types
- `SocketAddr`, `SocketAddrV4`, `SocketAddrV6` - wrap `std` socket address types

And adds support for `apollo_redaction::Redacted<T>` and `HashMap<K, V>` as configuration values.



## [0.0.1]

### ✨ Features

#### propagate ([#188](https://github.com/apollographql/apollo-platform-rs/pull/188)) by @BrynCooke

When using `#[cfg(...)]` attributes on enum variants, these are now correctly
propagated to all generated code.

#### propagate ([#184](https://github.com/apollographql/apollo-platform-rs/pull/184)) by @BrynCooke

Fields with `#[cfg(...)]` attributes are now supported. They previously would have generated code that did not compile.

#### add configuration support for common types ([#176](https://github.com/apollographql/apollo-platform-rs/pull/176)) by @BrynCooke

Adds a configuration support for common types, not the following types are covered:

- `std::time::Duration` - human-readable format (`30s`, `5m`, `1h30m`)
- `std::net::IpAddr`, `Ipv4Addr`, `Ipv6Addr`
- `url::Url`
- `http::Method`, `http::Uri`, `http::HeaderName`, `http::HeaderValue`
- `regex::Regex`
- Container types: `Option<T>`, `Vec<T>`, `Box<T>`, `Arc<T>`

External types are re-exported from the `types` module so users don't need
additional dependencies in their `Cargo.toml`.

#### highlight unexpected property key in validation errors ([#155](https://github.com/apollographql/apollo-platform-rs/pull/155)) by @BrynCooke

When a YAML configuration contains an unexpected property, the error now
highlights the property key name instead of the entire mapping value.
This makes it easier to identify which property needs to be removed.

#### add config attribute support for enum variants ([#146](https://github.com/apollographql/apollo-platform-rs/pull/146)) by @BrynCooke

Enum variants now support the full range of `#[config(...)]` attributes:

- `#[config(default)]` on variants to set the default enum value
- Field-level attributes on struct variant fields: `default`, `required`, `pattern`, and other validation attributes

This enables rich configuration patterns like defaulting to a specific variant with pre-configured field values, marking certain fields as required, and applying validation rules to variant fields.

#### Add shared configuration module for Apollo products ([#98](https://github.com/apollographql/apollo-platform-rs/pull/98)) by @goto-bus-stop


