---
type: fix
description: report a missing ruleset as one item, and give the ruleset and field separately in `policy check --json`
---

A ruleset that `repository.toml` declares but the repository lacks is now one drift item,
expected `"declared"` and actual `"missing"`, instead of one item per rule and bypass entry.

**The `--json` item shape has changed.** `name` used to hold a ruleset's quoted name and the
field together, as in `"\"trunk: review\" bypass release-app"`. It now holds only the name,
and a new `field` holds the part that differs, or `null` when the whole item does:

```json
{ "kind": "ruleset", "name": "trunk: review", "field": "bypass release-app", ... }
```

Scripts that read `name` for ruleset items should read `name` and `field` instead. Text
output is unchanged.
