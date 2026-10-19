---
type: feat
description: manage GitHub's extra approval for Copilot PRs with copilot_extra_approval
---

A ruleset in `[[policy.ruleset]]` can now set `copilot_extra_approval`, which maps
to GitHub's preview rule "Additional approval for unattributed Copilot pull
requests". `policy apply` sends it, and `policy check` compares it with the live
ruleset.

GitHub turns the rule on by default, so a ruleset with `merge_methods` that leaves
the key out keeps reporting drift. Set it on every such ruleset, to `false` where
the ruleset requires 0 approvals, since the rule has no effect there.
