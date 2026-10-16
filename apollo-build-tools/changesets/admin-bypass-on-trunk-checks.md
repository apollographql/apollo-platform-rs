---
type: feat
description: allow a bypass on the trunk ruleset that holds the required checks
---

A trunk ruleset with `required_checks` may now list bypass actors, like any other
ruleset, so `.build-tools/config.toml` decides who can merge past a broken
required check. Before, any bypass there was an error.
