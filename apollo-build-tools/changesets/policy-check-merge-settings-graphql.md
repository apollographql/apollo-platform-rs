---
type: fix
description: read merge settings through GraphQL when GitHub's REST API hides them
---

GitHub's REST API returns the repository's merge settings only to a token with Contents: write, so `policy check` and the release preflight couldn't verify them with a read-only token. They now read any setting REST leaves out through GraphQL, which returns the same values with read access. A setting neither returns is reported as needing Contents: write, instead of Administration: read, which never revealed it.
