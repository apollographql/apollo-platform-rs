---
type: feat
description: add `TrackGuard::set` for transitioning between named counter states
---

`TrackGuard::set` atomically moves an up-down counter from one attribute set to
another by decrementing the current attributes and incrementing the new ones.
This makes it easy to track state transitions (e.g. `idle` → `active`) without
manually managing counter increments and decrements.