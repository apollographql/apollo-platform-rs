# Changelog

All notable changes to **apollo-configuration** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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


