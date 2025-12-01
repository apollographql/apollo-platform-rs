---
type: fix
description: remove PR body validation from default checks
---

PR body validation is no longer included in defaults. The `check pr` command
now requires explicit validation flags rather than running `--title --body --changesets`
by default. This allows CI to skip body validation untill we agree on a format.