# Changelog

All notable changes to **apollo-errors-derive** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.0.1]

### 💥 Breaking Changes

#### add struct error support to apollo-errors-derive ([#100](https://github.com/apollographql/apollo-platform-rs/pull/100)) by @BrynCooke

Extends the derive macro to support struct-based errors in addition to enums.
Struct errors provide a simpler alternative when only a single error variant
is needed, avoiding unnecessary enum wrapping.

Struct errors support the same attributes as enum variants:

- `#[error("message")]` for the error message
- `#[diagnostic(code(...))]` for diagnostic codes
- `#[diagnostic(help(...))]`, `#[diagnostic(url(...))]`, `#[diagnostic(severity(...))]`
- `#[http_status(...)]` for HTTP status codes
- Field attributes: `#[extension]`, `#[source]`, `#[related]`, `#[label]`, `#[source_code]`
- Redaction strategies on fields


### ✨ Features

#### add ([#103](https://github.com/apollographql/apollo-platform-rs/pull/103)) by @BrynCooke

Fields marked with `#[from]` now automatically generate `From<FieldType>` implementations, similar to thiserror's behavior. This works for both struct and enum errors.

The `#[from]` attribute implies `#[source]`, so the field will also be used for error source chaining. Each struct or enum variant can have at most one `#[from]` field.


