---
type: feat
description: delete a release's branches once its merge-back PR merges
---

When a merge-back PR from `reconcile/<name>` merges, the new `release-cleanup.yml` workflow runs `release ci cleanup`, which deletes the release branch, its `-prep` and `-rc` branches and the merge-back branch. A branch is deleted only when every commit on it is reachable from one of the release's tags or the trunk, or, for the prep and merge-back branches, when its PR merged with the branch's current head. Any other branch is kept, and the command exits 2 (`unreleased_commits`), listing the branch and the commits no tag covers. Running it again deletes nothing and succeeds.

`release ci cleanup` and `release abort` refuse a branch under `branches.long_lived_prefix` (`lts/` by default) with exit code 2 (`long_lived_branch`), even when it's named on the command line.
