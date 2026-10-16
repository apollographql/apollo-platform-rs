---
type: feat!
description: rename the release commands, prep branches and workflows, and move release settings into .build-tools/config.toml
---

The release commands, branches and workflows now use the names in the build-tools specification. The old names are removed with no aliases.

**Commands:** `release finish` is now `release ship`. The steps only the release workflows run move into a `release ci` group that `release --help` doesn't list: `update` is `ci prep`, `branch-releases` is `ci manifest`, `publish-external-deps` is `ci external-deps`, `rc-create` is `ci rc-build`, `rc-tag` is `ci rc-tag`, `tag` is `ci tag`, `cargo-publish` is `ci crates-publish`, `github-release` is `ci github-release`, `reconcile` is `ci merge-back` and `slack-message` is `ci notify`. `release migrate-to-crates-io` is removed, because the move to crates.io is complete.

**Branches:** a release's prep branch, which carries its version bumps and changelog, is `release/<name>-prep` instead of `release/<name>-final`. The tool no longer recognises a `-final` branch, so ship or abort any release in progress with the previous version before you upgrade.

**Workflows:** `release-branches.yml` is now `release-prep.yml` and `release-publish.yml` is now `release-ship.yml`. Each release workflow takes the release's slug in a `release` input, such as `jolly-farmer` for `release/jolly-farmer`, instead of `branch` or `branch_name`. The `just` release recipes pass their arguments through, so `just release-plan apollo-cache --format json` replaces `release-plan-json` and `just release-start apollo-cache --version 1.0.0` replaces `release-start-version`.

**Settings:** the release settings move from `.release.toml` into `.build-tools/config.toml`, and every command that reads that file fails while `.release.toml` still exists. To migrate, move `[strategy]` and `[crates_io]` into `.build-tools/config.toml` unchanged. If the file doesn't exist yet, start it with `version = 1`. Then replace `[pr_checks] dependency_bot` with the dependency bot's actor:

```toml
# Before, in .release.toml
[pr_checks]
dependency_bot = "svc-secops"

# After, in .build-tools/config.toml
[actors.dependency-bot]
login = "svc-secops"
```

Then delete `.release.toml`.
