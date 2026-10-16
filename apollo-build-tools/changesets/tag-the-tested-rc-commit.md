---
type: fix
description: tag the RC commit that CI tested
---

`release ci rc-build` reports the commit it pushed as `rc_sha`, and `release ci rc-tag` now requires `--commit <SHA>` and tags that commit. RC tags no longer move to whatever the RC branch points at when tagging runs.
