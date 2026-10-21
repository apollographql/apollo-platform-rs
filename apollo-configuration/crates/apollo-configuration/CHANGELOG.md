# Changelog

All notable changes to **apollo-configuration** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.11.0]

### 💥 Breaking Changes

#### report all YAML syntax errors as `ConfigError::ParseError` ([#711](https://github.com/apollographql/apollo-platform-rs/pull/711)) by @SharkBaitDLS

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


### 🐛 Bug Fixes

#### keep secret values out of YAML read error messages ([#733](https://github.com/apollographql/apollo-platform-rs/pull/733)) by @SharkBaitDLS

When `ConfigParser::parse_yaml` could not read a value, the error message could quote it. For
example, `password: !!int hunter2` failed with `invalid value: string "hunter2", expected an
integer`, even when `password` is a `Redacted<T>` field or marked `x-apollo-secret: true` in a
supplied schema. The same happened with `!!bool`, `!!float` and `!!null` tags.

When the value is secret, the message now gives only its position:
`failed to read value at line 1 column 11 (message withheld: the value is secret)`. The
attached snippet still shows the value as `[REDACTED]`. Errors at other values keep their
message unchanged.

A single value written where a list or map of secrets is expected is now treated as a secret
too. For `tokens: Vec<Redacted<String>>`, both `tokens: !!int hunter2` and `tokens: hunter2`
used to show `hunter2` in the message and the snippet; now neither does. A value written where a
struct with a secret field is expected stays visible, because it can't be that field's value. So
does a value that another alternative accepts: with `#[serde(untagged)] enum OneOrMany {
One(String), Many(Vec<Redacted<String>>) }`, `v: public-visible` is read as a public `One`. An
alternative accepts a value only when the value is valid against it: with
`enum Keys { Enabled(bool), List(Vec<Redacted<String>>) }`, `keys: false` stays visible but
`keys: hunter2` is hidden, and a unit enum accepts only its variant names.

A secret written inline, such as `password: {a: hunter2}`, is now replaced up to its closing
bracket. The snippet used to read `password: [REDACTED]}`; it now reads `password: [REDACTED]`.

**If your configuration has any secret field** (any `Redacted<T>`, or `x-apollo-secret: true` in
a supplied schema), a document that repeats a key or holds more than one document no longer
quotes keys or values in its read error. This applies to every value in such a document, public
ones included. A repeated key fails with `a key is repeated at line L column C (key withheld: the
document may hold secret values)` instead of `duplicate entry with key "a"`; other errors fail
with `failed to read value at line L column C (message withheld: the document may hold secret
values)`. For a repeated key, the line and column are where the mapping that repeats it starts,
not where the key is repeated. They are left out when that mapping starts at the very top of the
file, or when the error has no position.
Configurations with no secret field keep the full message.



## [0.10.0]

### ✨ Features

#### support `f32` and `f64` fields in `#[configuration]` types ([#751](https://github.com/apollographql/apollo-platform-rs/pull/751)) by @BrynCooke

`#[configuration]` structs and enums can now have `f32` and `f64` fields.



## [0.9.1]

### ✨ Features

#### support const generic parameters on `#[configuration]` types ([#707](https://github.com/apollographql/apollo-platform-rs/pull/707)) by @goto-bus-stop

The `#[configuration]` attribute now supports const generic parameters.

Const generic parameters can be used in custom defaults and validation functions:

```rust
#[configuration]
struct CacheConfig<const DEFAULT_LIMIT: u64> {
    #[config(default = DEFAULT_LIMIT)]
    limit: u64,
}
```

Type parameters and lifetime parameters are not yet supported.



## [0.9.0]

### 💥 Breaking Changes

#### reject custom schemas that use the same `#Name` id twice ([#569](https://github.com/apollographql/apollo-platform-rs/pull/569)) by @BrynCooke

`ConfigParser::builder().build()` now returns an `invalid_schema` error when a custom schema
written for an older JSON Schema draft (4, 6 or 7) gives two parts the same `"$id": "#Name"`
(`"id": "#Name"` in draft 4). A reference to that name could pick either part, so a value marked
secret could appear in an error message.

**Migration:** rename one of the two ids and update the references to it.

Error messages also stop hiding a value reached only through `$dynamicRef` or `$recursiveRef` in
schema drafts where validation ignores those keywords.


### 🐛 Bug Fixes

#### refuse YAML with exponentially nested aliases within milliseconds ([#679](https://github.com/apollographql/apollo-platform-rs/pull/679)) by @SharkBaitDLS

`ConfigParser::parse_yaml` used to spend time and memory that grew tenfold with each level of
nesting before refusing a document whose aliases nest exponentially (a "billion laughs"
document), so a few hundred bytes of YAML could take minutes and exhaust memory. Such documents
are now refused within milliseconds with `repetition limit exceeded`, and the error gives the
line and column of the alias that crosses the limit.

Documents that loaded before still load: the limit is unchanged, and aliases may still expand to
about 100 times the document's own size.



## [0.8.0]

### 💥 Breaking Changes

#### type whole-value expansions by the type the schema declares ([#601](https://github.com/apollographql/apollo-platform-rs/pull/601)) by @BrynCooke

A whole-value reference such as `rate: ${env.RATE}` now takes the type the schema declares at its
position, including through unions. Alternatives that cannot hold the value are left aside, so a
position that is a number or one of a list of named constants receives the number: `RATE=0.5`
gives `0.5`. Where alternatives declare different types, the text stays.

**Migration.** Three cases change the value a configuration receives:

- A position the schema leaves unconstrained, such as a `serde_json::Value` field or a free-form
map value, receives the YAML value instead of a string. `SIZE=50` arrives as `50` rather than
`"50"`, `ENABLED=true` as `true`, and an empty or `~` value as `null`. Code that reads such a
field as a string should accept numbers, booleans and null too, or declare the field as a
string.
- A boolean field accepts `True` and `TRUE` as well as `true`, and the same forms of `false`.
`yes`, `on` and `1` remain expansion errors.
- Empty or `~` text at a field that declares a number or boolean and also admits null, such as
`Option<u32>`, gives `null` instead of an expansion error.

Fields declared as strings keep the expanded text, and other text that does not spell a declared
integer, number or boolean is still an expansion error.



## [0.7.2]

### 🐛 Bug Fixes

#### keep integers above i64::MAX exact ([#655](https://github.com/apollographql/apollo-platform-rs/pull/655)) by @BrynCooke

A YAML integer between `9223372036854775808` and `18446744073709551615` became a rounded
floating-point number, so a `u64` field could not receive it. Such integers now keep their exact
value.

#### redact secrets behind every schema keyword and under non-string keys ([#600](https://github.com/apollographql/apollo-platform-rs/pull/600)) by @BrynCooke

Diagnostics for an invalid document printed a secret in full when a supplied schema reached its
`x-apollo-secret` mark through `if`/`then`/`else`, `dependentSchemas`, `dependencies`, a keyword
beside a `$ref`, or `$dynamicRef`/`$recursiveRef`. Such secrets are now redacted from both the
source snippet and the error message. If a supplied schema can reach a secret through a keyword
such as `not` or `propertyNames`, diagnostics hide the whole value that keyword applies to, or the
whole document when that is the root.

A value under a mapping key that is not a string, such as `1` or `~`, is now redacted when the
schema marks a value there secret. This also applies to generated schemas. Generated schemas
otherwise keep their public values visible in diagnostics.


### ⚡ Performance

#### build parsers for large schemas faster, and parse valid documents faster ([#600](https://github.com/apollographql/apollo-platform-rs/pull/600)) by @BrynCooke

Building a `ConfigParser` now takes time in proportion to the size of its schema. In release
builds, a parser for a schema of around 400 KB builds in about 5 ms instead of 17 ms. Parsing a
document that has no errors also skips finding its secret values, which only diagnostics need.


### 🔧 Other Changes

#### require Rust 1.99 or newer ([#654](https://github.com/apollographql/apollo-platform-rs/pull/654)) by @rohan-b99

The crate now declares Rust 1.99 as its minimum supported Rust version. Cargo
reports the required version up front when an older toolchain tries to build it.



## [0.7.1]

### ✨ Features

#### implement `Configuration` for `()` ([#596](https://github.com/apollographql/apollo-platform-rs/pull/596)) by @BrynCooke

Code that is generic over `Configuration` can now use `()` for a component that takes no settings.
A `()` field accepts an absent or `null` value and rejects any other value, such as `{}`.



## [0.7.0]

### 💥 Breaking Changes

#### parse through a reusable `ConfigParser` that compiles the schema once ([#590](https://github.com/apollographql/apollo-platform-rs/pull/590)) by @BrynCooke

`parse_yaml(text, &options)` compiled the validation schema on every call. It is replaced by
`ConfigParser`: build a parser once, then parse as many documents as you like with it. Building
compiles the schema; each parse only processes the document. A parser is `Send + Sync`, so it
can be kept for the life of the process and shared between threads.

**Migration.** The settings on `ParseYamlOptions` move to `ConfigParser::builder()` under the
same names (`add_variables`, `inject`, `schema`, `draft`), and `parse_yaml` becomes a method on
the built parser:

```rust
// Before
let options = ParseYamlOptions::default().add_variables(EnvVariables);
let config: Config = parse_yaml(text, &options)?;

// After
let parser = ConfigParser::<Config>::builder()
    .add_variables(EnvVariables)
    .build()?;
let config = parser.parse_yaml(text)?;
```

`parse_yaml(text, &Default::default())` becomes
`ConfigParser::<Config>::builder().build()?.parse_yaml(text)`. Keep the parser rather than
building one per document when you parse more than once.

An invalid schema, or a schema that is invalid under the selected draft, is now reported as
`ConfigError::InvalidSchema` by `build()` rather than by each parse. `parse_yaml` reports only
problems with the document.

`VariableProvider` now requires `Send + Sync`, so that a parser holding providers can be shared
between threads.


### 🐛 Bug Fixes

#### report validation errors in flattened fields at the parent's location ([#587](https://github.com/apollographql/apollo-platform-rs/pull/587)) by @BrynCooke

A field marked `#[serde(flatten)]` merges its properties into the parent object. Validation
errors from such a field now point at the property in the parent, as written in the YAML
document, instead of at a nonexistent nested key named after the Rust field.



## [0.6.3]

### 🐛 Bug Fixes

#### reject schemas whose `$id` or `$anchor` values name the same location twice ([#568](https://github.com/apollographql/apollo-platform-rs/pull/568)) by @BrynCooke

A schema that declared the same resolved `$id` in two places, or the same
`$anchor` name twice within one resource, was accepted, and a `$ref` to it
picked one of them arbitrarily. The winning copy's keywords applied, while
keywords on the losing copy — including the annotation that marks a field
secret — were ignored, so a secret could be printed in the clear in a
validation diagnostic.

Such a schema is now refused with an `invalid_schema` error naming the URI or
anchor that two schemas claim. Give each resource an `$id` that resolves to a
distinct URI and each anchor a distinct name, or nest them so their scopes
differ.

The same `$id` or anchor name in two scopes is still fine, since the enclosing
`$id` values make the resolved URIs differ. So is one node spelling a single
name as both `$anchor` and `$dynamicAnchor`.

#### follow reference chains of any length, stopping only at a cycle ([#568](https://github.com/apollographql/apollo-platform-rs/pull/568)) by @BrynCooke

In expansion and redaction, long `$ref` chains were cut off before reaching their terminal schema.
Expansion could not learn the declared type, leaving a `${...}` value at an integer field as a
string that then failed validation. Redaction conservatively treated public values reached through
such chains as secret in diagnostics.

Chains are now followed to their end whatever their length. A chain that revisits a node cycles, and
is refused as before.

#### resolve $id- and $anchor-based schema references ([#568](https://github.com/apollographql/apollo-platform-rs/pull/568)) by @BrynCooke

Secret redaction and `${...}` expansion now follow references to `$id` resources and named
anchors within a custom schema, including relative references beneath a nested `$id`.
This prevents referenced secrets from appearing in diagnostics and lets expanded values use
the referenced field's declared type. Reference resolution uses the selected or declared draft.

A schema whose reference cannot be resolved now reports the reference itself rather than the
underlying registry failure.

#### resolve bundled custom meta-schemas before selecting the validation draft ([#568](https://github.com/apollographql/apollo-platform-rs/pull/568)) by @BrynCooke

Caller-supplied schemas can declare a custom `$schema` whose meta-schema is bundled
in the same document. Parsing now resolves that meta-schema's underlying draft
before preparing reference resolution, coercion, and redaction, instead of panicking.
An explicit `.draft(...)` still takes precedence. Unavailable or invalid schemas
return an `invalid_schema` error.

#### redact secret fields reached through local JSON Pointer references ([#566](https://github.com/apollographql/apollo-platform-rs/pull/566)) by @BrynCooke

Diagnostics now redact secret fields reached through local JSON Pointer references, including
draft-07 `#/definitions/Name` references and paths outside `$defs`. Previously, error snippets
could expose these fields in clear text.


### 🔧 Other Changes

#### update jsonschema crate to v0.56 ([#511](https://github.com/apollographql/apollo-platform-rs/pull/511)) by @goto-bus-stop



## [0.6.2]

### 🐛 Bug Fixes

#### expand numeric and boolean values in nested configuration with allOf schemas ([#563](https://github.com/apollographql/apollo-platform-rs/pull/563)) by @BrynCooke

Whole-value `${...}` references now expand to numbers and booleans in nested configuration
when the supplied schema wraps a field reference in `allOf`.

This includes Draft 7 schemas with descriptions or defaults alongside field references.
Conflicting or unsupported declared types keep the expanded value as a string.



## [0.6.1]

### 🐛 Bug Fixes

#### highlight invalid YAML values when configuration fields are renamed ([#560](https://github.com/apollographql/apollo-platform-rs/pull/560)) by @BrynCooke

Custom validation errors now highlight the offending YAML value when you rename fields or
enum variants with Serde's `rename`, `rename_all`, or `rename_all_fields` attributes.

You can also use `#[serde(...)]` attributes on `#[configuration]` structs, including
`#[serde(rename_all = "camelCase")]` to accept camelCase YAML keys.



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

Keep secrets out of custom validation messages. Standalone `validate()` preserves
these messages as supplied, so avoid calling `unredact()` when constructing them.

#### hide secret values in configuration errors ([#540](https://github.com/apollographql/apollo-platform-rs/pull/540)) by @BrynCooke

Configuration errors now hide `Redacted<T>` values in YAML snippets and
schema-validation messages. Environment-variable references such as `${env.VAR}`
remain readable.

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


