---
type: feat
description: the release app merges the merge-back PR once its checks pass
---

`release ci merge-back` now records the commit it pushes with a `Release: merge-back` check run. The new `release-merge-back.yml` workflow runs `release ci land` whenever a check finishes on a `reconcile/` branch, and `land` squash-merges the PR once every check the trunk requires has passed on that commit. The merge is pinned to that commit, so if anyone else pushes to the branch the PR is left for normal review. GitHub auto-merge isn't used.

When a required check fails or the PR conflicts with the trunk, the PR stays open and `land` exits 2 (`checks_failed` or `merge_back_conflicted`), naming the check or the conflict and what to do next. The release app's token needs Checks: write.
