---
type: refactor
description: read the repository rules from `.build-tools/config.toml`
---

`.build-tools/config.toml` is the one file for apollo-build-tools' configuration.
The accounts the rules name are in `[actors.*]` at the top level, and the rules
themselves are under `[policy]`: `[policy.settings]`, `[policy.checks.<group>]`
and `[[policy.ruleset]]`.
