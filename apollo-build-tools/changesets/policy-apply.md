---
type: feat
description: add `policy apply` to change the repository's merge settings to match `config.toml`
---

`apollo-build-tools policy apply` prints the merge settings that differ from
`.build-tools/config.toml`, asks for confirmation, and updates them with your
`gh` login. `--dry-run` prints the changes without making them, and `--yes` skips the
confirmation. Without `--yes`, `policy apply` refuses to run when stdin isn't a terminal.

It lists everything else `policy check` reports, such as rulesets, classic branch
protection and the `RELEASE_BOT_LOGIN` variable, for an admin to fix by hand. It refuses
to change anything while an item can't be read, and it doesn't run in CI.
