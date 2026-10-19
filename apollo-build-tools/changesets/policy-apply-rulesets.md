---
type: feat
description: create, update and prune rulesets with `policy apply`
---

`policy apply` now also makes the repository's rulesets match `.build-tools/config.toml`: it
updates each declared ruleset that differs and creates each that's missing, with the
actors and check apps the file names. `--prune` deletes repository rulesets the file
doesn't declare, after the declared ones are in place; without it they're listed and
kept.

Rulesets are matched by name, so renaming one in the file looks like a new ruleset plus
an undeclared one. `policy apply` creates the new one and `--prune` deletes the old one;
until then both apply, so an admin may need to bypass a ruleset to merge. The plan warns
when a ruleset it would create shares a pattern with an undeclared one, comparing
patterns after removing `refs/heads/` or `refs/tags/` and reading `~DEFAULT_BRANCH` as
the default branch. Glob overlaps such as `release/*` and `release/**` aren't detected.
