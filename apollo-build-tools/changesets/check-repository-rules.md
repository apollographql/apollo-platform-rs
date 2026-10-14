---
type: feat
description: add `policy check` to compare the repository's GitHub rules with `config.toml`
---

`apollo-build-tools policy check` reports where the repository's merge settings, rulesets
and ruleset bypass lists differ from the `[policy]` rules in `.build-tools/config.toml`. A ruleset the
file doesn't declare is reported with everything it turns on and everyone who may bypass
it. It exits 0 when they match, 1 on an error or an item the token can't read, and 2 on
drift. `--partial-ok` reports what it could read instead of failing, and `--json` prints
the result for scripts.

It also checks that each required check runs: a required check is drift unless it reported,
from the declared app, on at least one of the last 10 pull request heads into a branch the
ruleset covers. A check counts whether it reported as a check run or as a commit status,
so checks from apps such as Codecov work too, and a ruleset's `required_checks` can list
several check groups, one per app. It reports classic branch protection as drift on any
branch a declared ruleset covers, since the two together make merges fail with no visible
cause.
