---
type: feat
description: declare repository Actions variables in `[policy.variables]` and set them with `policy apply`
---

`.build-tools/config.toml` can now declare repository Actions variables in
`[policy.variables]`. Each value is the text to set, or `{ actor = "<name>" }` for that
actor's `login`:

```toml
[policy.variables]
RELEASE_BOT_LOGIN = { actor = "release-app" }
```

`policy check` reports each declared variable that isn't set or differs, and
`policy apply` creates or updates it. Variables the file doesn't declare are never
read or changed. The Update Prep Branch job in `release-prep.yml` needs
`RELEASE_BOT_LOGIN`, and fails on every push to a release branch while it's unset.

Variables are written last, after the merge settings and rulesets, and `--dry-run`
lists them with the other changes. Setting them needs Variables: write. When the token
lacks it, every rule change is still made, the error names the permission, and running
`policy apply` again once it's granted sets only the variables.
