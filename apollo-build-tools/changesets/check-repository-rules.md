---
type: feat
description: add `policy check` to compare the repository's GitHub rules with `repository.toml`
---

`apollo-build-tools policy check` reports where the repository's merge settings, rulesets
and ruleset bypass lists differ from `build/build-tools/repository.toml`. A ruleset the
file doesn't declare is reported with everything it turns on and everyone who may bypass
it. It exits 0 when they match, 1 on an error or an item the token can't read, and 2 on
drift. `--partial-ok` reports what it could read instead of failing, and `--json` prints
the result for scripts.
