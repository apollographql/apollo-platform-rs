---
type: feat!
description: commands exit 2 when a guard refuses and 1 on any other failure, never 0
---

Every command now exits 0 on success, 1 on an error and 2 when a guard refuses because the action would be unsafe in the current state. A refusal's message names the guard and how to get past it, so a script can tell "fix the input" from "change the state first".

New refusals that exit 2:

- `release ship` with a prep PR that isn't merged (`prep_not_merged`). It exited 1 without a terminal, and 0 in a terminal.
- `release ci rc-build` after the release's final tag exists (`release_shipped`) or its prep PR merged (`prep_merged`). These exited 1.

`release start` and `release ship` keep exiting 2 when the merge settings refuse them (`policy_drift`), and `policy check` keeps exiting 2 on drift.

These failures exited 0 in a terminal and now exit 1: `release start` on a crate with no changes, with an unpublished dependency or a missing license, or when you decline to start; `release abort` when you decline, when you're on the release branch and its configured trunk doesn't exist, or when a branch can't be deleted (also without a terminal); `release rc` when the release branch doesn't exist; `release ship` when the prep branch has no PR. Invalid arguments now exit 1 instead of 2, so 2 always means a refusal.

If a script checks exit codes, treat 2 as "change the state first" and 1 as "fix the input"; `release ship` on an unmerged prep PR now exits 2.
