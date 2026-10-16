---
type: docs
description: run `policy check` in CI with the release app
---

The `Repository rules` workflow mints its token from the release app's
`AUTOMATION_APP_CLIENT_ID` variable and `AUTOMATION_APP_PRIVATE_KEY` secret, so it
needs no separate app or `repository-rules` environment. The token is limited to the
read permissions `policy check` needs. Those permissions now also list Contents: read,
which is needed to list protected branches.
