---
type: feat!
description: change error code format from SCREAMING_SNAKE_CASE to namespace::code
---

Error codes now use a lowercase `namespace::code` format (e.g., `db::connection_failed`)
instead of the previous `SCREAMING_SNAKE_CASE` format (e.g., `DB_CONNECTION_FAILED`).

Migration: Update all `#[diagnostic(code(...))]` attributes to use the new format.
Codes must have at least two `::` separated segments, all lowercase.

Before: `#[diagnostic(code(DB_CONNECTION_FAILED))]`
After: `#[diagnostic(code(db::connection_failed))]`

See the docs for further guidance on error code structure.