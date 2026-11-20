---
type: fix
description: reject workspace crates that depend on themselves
---

The new `check self-dependencies` command, run as `just self-dependency-check`, fails when a workspace crate lists itself in any dependency table, including `[target.*]` tables and entries renamed with `package =`. The error names the crate and table and suggests a `[[test]]` target with `required-features`, or `cfg(test)`, instead. `release ci prep`, `release ci rc-build`, `release ci tag`, `release ci rc-tag` and `release ci crates-publish` run the same check before they change anything.
