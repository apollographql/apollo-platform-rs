---
type: feat!
description: parse through a reusable `ConfigParser` that compiles the schema once
---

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
