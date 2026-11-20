---
type: feat!
description: every question has a flag, and runs that can't ask fail instead of skipping questions
---

`release start`, `release plan`, `release rc`, `release ship`, `release abort`, `policy apply` and the other commands that ask which crate now decide whether they can ask a question the same way: only when standard input and standard error are terminals and the run isn't in CI. Setting `CI` or passing `--ci` counts as CI. Every question has a flag that answers it, so a script gets exactly what a person giving the same answers would:

- `--include <CRATE>` and `--exclude <CRATE>` answer which related crates join the release. `--exclude` also leaves out an optional crate when asked for its bump.
- `--bump [CRATE=]LEVEL` answers a crate's version bump with `patch`, `minor` or `major`. Without `CRATE=`, it bumps the crate being released.
- `--yes` skips the confirmation and takes the default answer to every question that has one. `release plan`, `release start` and `release abort` gain it.

**Runs that can't ask now fail instead of skipping questions.** Before, `release start` and `release plan` without a terminal skipped the related-crate and version-bump questions and used the suggested answers, `release start` started without confirmation, and `release abort` deleted the branches without confirmation. Now they fail and name the flags each unanswered question needs, for example `Can't ask here, so pass <BRANCH>`. To keep the old behaviour in a script, add `--yes`:

```bash
# Before
apollo-build-tools release start apollo-cache < /dev/null
apollo-build-tools release abort release/jolly-farmer < /dev/null

# After
apollo-build-tools release start apollo-cache --yes
apollo-build-tools release abort release/jolly-farmer --yes
```

With `--yes`, `release plan` and `release start` include the related crates with unreleased changes, as pressing Enter at the question does. Pass `--exclude <CRATE>` for each one to leave out.

`release plan` now asks the same questions as `release start`, including whether to leave out an optional crate, and shows the plan that the answers give.

`--version` takes a semantic version and is checked when the command is parsed.
