---
type: feat!
description: --json replaces --format json, and commands that change state keep stdout empty
---

`release plan` and `info crates` take `--json` instead of `--format json`, matching `policy check`. With `--json`, stdout carries exactly one JSON document and nothing else; progress and messages go to stderr.

```bash
# Before
apollo-build-tools release plan apollo-cache --format json
apollo-build-tools info crates --format json

# After
apollo-build-tools release plan apollo-cache --json
apollo-build-tools info crates --json
```

`release plan --json` can't be combined with `--diff`. When the crate has no changes since its last release, `release plan` now says so on stderr and exits 0 instead of 1; with `--json` it prints the plan with `primary_has_changes` set to `false`.

`release start`, `release rc`, `release ship`, `release abort` and `policy apply` print everything to stderr, so their stdout is empty. A script that read their stdout should read stderr instead.
