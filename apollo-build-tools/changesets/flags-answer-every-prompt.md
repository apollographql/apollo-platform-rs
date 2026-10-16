---
type: feat!
description: commands that can't ask a question fail and name the flag that answers it
---

`release start`, `release plan`, `release rc`, `release ship`, `release abort`, `policy apply` and the other commands that ask which crate now decide whether they can ask a question the same way: only when standard input and standard error are terminals and the run isn't in CI. Setting `CI` or passing `--ci` counts as CI. When it can't ask, a command fails and names the argument or flag that answers each question, for example `Can't ask here, so pass <BRANCH>`.

`release start` and `release plan` are the exception: without a prompt they need the crate argument and, as before, use the suggested version, leave out related crates and don't ask for confirmation. In CI they now do this even at a terminal, where before they asked.

**`release abort` now needs `--yes` when it can't ask**, unless `--dry-run` is passed. Before, it deleted the branches without confirmation. To keep the old behaviour in a script, add `--yes`:

```bash
# Before
apollo-build-tools release abort release/jolly-farmer < /dev/null

# After
apollo-build-tools release abort release/jolly-farmer --yes
```
