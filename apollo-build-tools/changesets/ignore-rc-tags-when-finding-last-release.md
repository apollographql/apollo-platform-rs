---
type: fix
description: ignore release candidate tags when finding a crate's last release
---

Release planning took the newest tag as a crate's last release, and git sorts `core@0.2.0-rc.1` above `core@0.2.0`. Once a crate had an RC tag, `release plan` counted commits from the RC, even after the final shipped, and dependents could be re-pinned to the RC version. A crate's last release is now its newest tag without a prerelease suffix: `core@0.1.0` while `core@0.2.0-rc.1` is in flight, and `core@0.2.0` once it ships.
