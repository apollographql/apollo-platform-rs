---
type: feat
description: refuse to start or finish a release while the merge settings break release planning
---

`release start` and `release finish` now check the repository's GitHub rules before
they change anything. They refuse, exiting 2 with the guard code `policy_drift`, when
the repository allows merge commits or rebase merges, when the squash commit title
isn't the PR title, or when the rules for the trunk or the release branch allow a merge
method other than squash. Any of these would let commit subjects that no check
validated into release planning.

Other differences from `config.toml`'s `[policy]` section, and anything your token
can't read, are printed as warnings. Without `config.toml` or its `[policy]` section,
the check is skipped with a warning.
