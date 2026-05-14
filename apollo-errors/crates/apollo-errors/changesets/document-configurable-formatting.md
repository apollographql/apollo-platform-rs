---
type: docs
description: document configurable error formatting, per-renderer format defaults, and rename override behavior
---

`FieldCase` and `CodeCase` variants now include concrete before/after output examples in
rustdoc (e.g. `"config_file"` → `"configFile"` for `CamelCase`,
`"config::invalid_port"` → `"CONFIG_INVALID_PORT"` for `ScreamingSnakeCase`).

`NegotiationConfig::with_format_config` now documents the built-in format defaults for
every renderer and that overrides take precedence over those defaults.

The `tower.md` book chapter now covers:

- **Format defaults table** — field name and error code defaults for each renderer
- **End-to-end example** — the same error type rendered under JSON and GraphQL `Accept`
  headers with default `ErrorLayer` configuration, showing the difference in field casing
  and error code format
- **Custom configuration examples** — `with_mapping` and `with_format_config` with
  rendered output for each

The `error-types.md` chapter clarifies that `#[extension(rename = "...")]` is the
canonical word used for all runtime case transformations — the Rust field name is never
used in output when a rename is present.
