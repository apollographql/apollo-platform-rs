---
type: feat
description: add AI-generated PR body from template
---

The `pr create` command now uses AI to fill in the PR body template
automatically. When a `.github/PULL_REQUEST_TEMPLATE.md` exists, the AI
will populate each section based on the code changes. Falls back to the
empty template if AI is unavailable or `--no-ai` is specified.