---
type: feat!
description: "`policy check` warns about items it can't read instead of failing, and checks hidden bypass lists by count"
---

Items the token can't read are now listed as warnings and no longer fail `policy check`: it exits 0 when the repository matches or only unreadable items remain, 1 on an error, and 2 on drift. In CI each one is also a warning annotation. `--partial-ok` is removed, because there's nothing left for it to accept.

GitHub hides a ruleset's bypass list from a token without Administration: write. For a hidden list, `policy check` now compares the number of entries with the number declared and, when the token belongs to the release app (its login matches `actors.release-app.login`, with or without a trailing `[bot]`), compares the release app's own bypass with its declared mode. A difference in either is drift. Each declared entry these don't account for is listed as unverified, needing Administration: write, and in `--json` each unverified item has a `hidden_bypass` field that is `true` for these entries.

**Migration:** drop `--partial-ok` from any `policy check` command; it now behaves that way by default.
