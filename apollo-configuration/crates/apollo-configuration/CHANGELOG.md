# Changelog

All notable changes to **apollo-configuration** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.6.0]

### 💥 Breaking Changes

#### rename the Overridable fallback to default ([#555](https://github.com/apollographql/apollo-platform-rs/pull/555)) by @BrynCooke

Rename `Overridable::global` to `default` in Rust and configuration documents.
`resolve(key)` uses `default` when the key has no override. Overrides still replace
the whole value.

Replace `global:` with `default:`. The old spelling and other unknown fields are rejected.

#### support file expansion and custom expansion kinds ([#543](https://github.com/apollographql/apollo-platform-rs/pull/543)) by @BrynCooke

Enable `${file.PATH}` with `ParseYamlOptions::default().add_variables(FileVariables)`.
Files must contain UTF-8. Expansion removes one trailing LF or CRLF; a missing file
uses `:-fallback` when supplied and otherwise produces an error. Other failures,
including invalid UTF-8 and unreadable files, remain errors even with a fallback.
Relative paths resolve against the process working directory.

**Migration:** custom providers now receive the kind prefix and return
`Result<String, LookupError>`:

```rust
// Before
fn get<'a>(&'a self, name: &str) -> Result<Cow<'a, str>, VarError>;

// After
fn get(&self, reference: &str) -> Result<String, LookupError>;
```

Use `argument_for_kind(reference, "env")` to extract a name. Return
`LookupError::UnrecognizedKind` to try the next provider. The first provider
recognizing the kind determines the result. The reference excludes its fallback suffix.

Diagnostic codes now use `apollo::configuration::expansion_*` instead of `env_*`.

Expansion remains opt-in. Replace `.variables(provider)` with `.add_variables(provider)`.
Repeated calls append providers in lookup order; default options contain none.

#### name environment variables and CLI flags in diagnostics for injected configuration values ([#539](https://github.com/apollographql/apollo-platform-rs/pull/539)) by @BrynCooke

Use `ParseYamlOptions::inject` to override configuration values with values read from environment
variables or CLI flags. Errors name the variable or flag that supplied an invalid value.
With a variable provider configured, `${env.X}` references in overrides expand too.
Empty paths, non-object ancestors, populated objects at the target path, and duplicate or
overlapping injections are rejected.

Schema errors mask injected values, including values inside a YAML section that failed
validation. Deserialization and simple validation errors also replace messages containing a
literal, nonempty string from an injected value. Numbers and booleans are checked when the
error location is marked secret. Keep secrets out of custom diagnostic messages passed to
`ErrorCollector::report` or `report_at`; these messages are printed as supplied.

For errors involving several fields, use `errors.report_at(["left", "right"], diagnostic)`
or `errors.report_simple_at(["left", "right"], message)` to name their injection sources.
Pass child property names or array indices relative to the current collector.

**Migration:** change `#[label]` fields supplied by `ErrorCollector::span()` from
`SourceSpan` to `Option<SourceSpan>` so injected values omit the YAML label. For multiple
labels, collect `[a.label("…"), b.label("…")].into_iter().flatten()`.


### ✨ Features

#### expand numeric and boolean values using their schema types ([#544](https://github.com/apollographql/apollo-platform-rs/pull/544)) by @BrynCooke

Whole-value references such as `concurrency: ${env.MAX_CONCURRENCY}` become numbers
or booleans when the schema declares that type. Invalid values produce an expansion
diagnostic identifying the configuration field or injected input.

String fields, partial substitutions such as `prefix-${env.X}`, and ambiguous schema
alternatives preserve the expanded text.

#### support custom JSON Schemas and explicit validation drafts ([#542](https://github.com/apollographql/apollo-platform-rs/pull/542)) by @BrynCooke

Use `ParseYamlOptions::schema` to supply a JSON Schema for configuration validation. Start with `export_json_schema::<T>()` and edit the result—for example, add `additionalProperties: false` to reject unknown fields on a type using `#[serde(flatten)]`. Preserve the generated `x-apollo-secret: true` annotations so diagnostics redact secret values.

Use `ParseYamlOptions::draft` to select a JSON Schema draft, overriding the schema's `$schema` declaration. Values must still deserialize into your configuration type and pass its custom validation.

Invalid supplied schemas and validator construction failures return `ConfigError::InvalidSchema`.


### 🐛 Bug Fixes

#### redact YAML anchor sources used by secret fields ([#553](https://github.com/apollographql/apollo-platform-rs/pull/553)) by @BrynCooke

Diagnostics now redact the original anchor when a secret field uses a YAML alias.
Aliases to objects and arrays preserve redaction of their secret children while
keeping public siblings readable.

#### redact secrets in unevaluated schema values and invalid expansion references ([#554](https://github.com/apollographql/apollo-platform-rs/pull/554)) by @BrynCooke

Diagnostics now honor secret annotations under `unevaluatedProperties` and
`unevaluatedItems`, including errors that quote an array's rejected items.
Because evaluation can depend on sibling schemas, these annotations conservatively
redact matching container values even if another schema evaluates them.

Unprefixed `${...}` values at secret fields are redacted in diagnostic snippets.

Standalone `validate()` preserves custom messages. Its documentation now explains
that validators must keep secrets out of those messages; this path has no document
or schema to identify sensitive values.

#### stop secrets leaking into parse diagnostics through the source snippet and schema-validation messages ([#540](https://github.com/apollographql/apollo-platform-rs/pull/540)) by @BrynCooke

A configuration error printed the document around it, and that snippet showed whatever happened to be nearby — including the value of a `Redacted<T>` field a couple of lines up. Given this config:

```yaml
redis:
  password: hunter2
  pool_size: "twenty"
```

the error about `pool_size` used to print the password alongside it:

```
  × "twenty" is not of type "integer"
   ╭─[3:14]
 2 │   password: hunter2
 3 │   pool_size: "twenty"
   ·              ───┬───
   ·                 ╰── "twenty" is not of type "integer"
```

and now prints:

```
  × "twenty" is not of type "integer"
   ╭─[3:14]
 2 │   password: [REDACTED]
 3 │   pool_size: "twenty"
   ·              ───┬───
   ·                 ╰── "twenty" is not of type "integer"
```

An error *about* the secret field also used to quote the value in its own message, because schema validation runs before any field has become a `Redacted<T>` and so had nothing to ask. A password written as a bare number, against a field typed `Redacted<String>`, reported:

```
  × 8675309 is not of type "string"
```

and now reports:

```
  × value failed schema validation (type)
```

A secret written as `${env.VAR}` is left readable, because the document never held the resolved value — the variable's name is what is printed, and that is what you need to see.

Any field typed `Redacted<T>` is covered.

One limitation is documented rather than fixed: a secret supplied through a YAML anchor is still printed at the anchor. See the crate docs.

#### parse YAML through the maintained saphyr crates instead of a pinned fork ([#548](https://github.com/apollographql/apollo-platform-rs/pull/548)) by @BrynCooke

`apollo-configuration` now depends directly on the upstream `saphyr` and `saphyr-parser` crates instead of an internal fork pinned to their 0.0.7 release. That release could enter an infinite loop on certain malformed or short YAML input. Parsing untrusted or malformed configuration now returns a parse error instead of hanging.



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


