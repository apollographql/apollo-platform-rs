---
type: fix
description: split PR workflows for CI stability
---

Split PR workflows into `pr-validate.yml` and `pr.yml` to prevent CI status from being invalidated when PR titles or descriptions are edited.