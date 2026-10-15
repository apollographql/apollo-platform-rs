---
type: feat
description: configure the trunk, tag names, RC naming and repository in .build-tools/config.toml
---

`.build-tools/config.toml` accepts four more release sections, so a repository that doesn't use `main`, `crate@version` tags or `-rc.N` versions can still use the release commands. Each key's default is the name the tool used before, so a file that sets none of them behaves as it did.

```toml
[repository]
github = "acme/widgets"            # default: the origin remote's repository

[branches]
trunk = "dev"                      # default: "main"
long_lived_prefix = "maint/"       # default: "lts/"

[tags]
template = "v{version}-{crate}"    # default: "{crate}@{version}"

[prerelease]
identifier = "beta"                # default: "rc"
first = 0                          # default: 1
```

Every command that reads the file checks these keys when it starts, and an error names the key. For example, a template without `{version}` fails with `tags.template must contain {version} exactly once`.

A tag only counts for the longest crate name it fits. Under `v{version}-{crate}`, a tag like `v1.2.0-my-crate` is read as `my-crate` 1.2.0, not as a prerelease of `crate`.

The repository is no longer hard-coded. When neither `--github-repo` nor `repository.github` is set, changelog and release links use the `origin` remote's repository, and a command that needs it fails, naming `repository.github`, when `origin` isn't on GitHub. `workspace.metadata.release.repository` in `Cargo.toml` is no longer read.

`release start --git-ref` and `check commits --base` now default to the trunk, and `release abort` switches to the trunk instead of trying `main` and then `master`.
