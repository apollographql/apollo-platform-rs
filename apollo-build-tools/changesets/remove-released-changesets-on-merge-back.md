---
type: fix
description: keep cherry-picked changesets from returning to main after a release
---

The reconciliation PR now comes from `reconcile/<name>`, which merges `main` into the
release branch and removes the changesets the release consumed. Previously, squash-merging
it left the changeset of every fix cherry-picked into the release on `main`, and the next
release plan proposed a patch release for fixes that had already shipped.

`.release.json` records the changesets a release consumed and the `main` commits it
cherry-picked, including picks made by hand. Release planning skips commits the last
release picked.

If `main` and the release branch changed the same lines, the publish workflow's Merge Back job
fails and prints the steps to finish the merge-back by hand. The release itself is already
published, and re-running the job resumes from the pushed `reconcile/<name>` branch.
