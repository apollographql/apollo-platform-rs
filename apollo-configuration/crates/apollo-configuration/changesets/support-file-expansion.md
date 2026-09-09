---
type: feat!
description: support file expansion and custom expansion kinds
---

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
