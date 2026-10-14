# Development Guide

This guide covers the day-to-day contributor workflow: how to write commits,
author changesets, and open pull requests. For deeper reference (validation
internals, release process, CLI flags), see the
[`apollo-build-tools` book](./apollo-build-tools/book/src/SUMMARY.md).

## Workflow at a Glance

```sh
# 1. Create a branch and make your changes.
git checkout -b <branch>

# 2. Format before every commit.
just fmt

# 3. Commit using conventional commit format (see "Commits" below).
git commit -m 'feat(apollo-cache): add LRU eviction policy'

# 4. Add a changeset if users of a library crate will notice
#    the change (see "Changesets" below). Commit it.
git add apollo-cache/changesets/add-lru-eviction.md
git commit -m 'docs(apollo-cache): changeset for LRU eviction'

# 5. Validate locally before pushing.
just ci
just lint-commits
just pr-check          # checks PR-style rules without needing an open PR

# 6. Push and open a PR (see "Pull Requests" below).
git push -u origin <branch>
gh pr create --fill
```

## Commits

All commits must follow the [Conventional Commits](https://www.conventionalcommits.org/)
format. Conventional commits drive version bumps and are validated in CI.

```
<type>(<scope>)[!]: <description>

[optional body]

[optional footer]
```

### Guidelines

- **Run `just fmt` before every commit.** Formatting noise drowns the real
  diff and CI's `fmt-check` will fail without it.
- **Small and self-contained.** Each commit should compile, pass tests, and be
  reviewable in isolation.
- **One purpose per commit.** Never mix refactoring with feature changes.
- **Coherent story.** The commits on a branch should read as a logical sequence.
- **Always include a scope.** Use the affected crate name
  (e.g., `feat(apollo-cache):`).
- **Mark breaking changes with `!`.** CI runs `cargo-semver-checks` and will
  fail if a breaking change is not marked.
- **Body explains *why*.** State what changed, why it changed, and any
  technical detail useful to a reviewer. Skip detail that is obvious from the
  diff.
- **No co-authors and no AI attribution** in commit messages.

### Types

| Type       | Bump   | Use for                                     |
|------------|--------|---------------------------------------------|
| `feat`     | minor  | New user-visible functionality              |
| `fix`      | patch  | Bug fix                                     |
| `perf`     | patch  | Performance improvement                     |
| `refactor` | none   | Code change with no behavioural difference  |
| `docs`     | none   | Documentation only                          |
| `test`     | none   | Test changes only                           |
| `build`    | none   | Build system or dependencies                |
| `ci`       | none   | CI configuration                            |
| `chore`    | none   | Tooling or housekeeping                     |
| `style`    | none   | Formatting, whitespace                      |
| `revert`   | varies | Revert a previous commit                    |

Validate locally with `just lint-commits`.

## Changesets

A PR must include a changeset when it changes a library crate in a way its
users will notice or need to handle. Changesets are rolled up into
`CHANGELOG.md` at release time, so they are written **for the users of the
crate** — not for reviewers of the PR.

### Authoring a Changeset

Create a markdown file under the affected crate's `changesets/` directory:

```sh
# Single-crate layout
$EDITOR apollo-cache/changesets/add-lru-eviction.md

# Nested layout (apollo-errors, apollo-http, apollo-opentelemetry)
$EDITOR apollo-errors/crates/apollo-errors/changesets/add-custom-serializers.md
```

Filename rules:

- Lowercase, hyphen-separated, ending in `.md`.
- Short and descriptive — it does not appear in the changelog, but should be
  unique within the directory and easy to identify in a PR diff.
- Avoid PR numbers or dates in the filename. They are not stable while the
  PR evolves.

For **proc-macro crates**, put the changeset in the main crate that re-exports
the macro (e.g., `apollo-errors`), not in the proc-macro crate itself. Users
depend on and read the changelog of the main crate.

If unsure where it goes, run `just changeset-list` to see existing
locations for that crate.

### Format

```markdown
---
type: feat
description: add support for custom serializers
---

Adds a `Serializer` trait that users can implement for custom serialization:

```rust
impl Serializer for MySerializer {
    fn serialize(&self, value: &Error) -> String { /* ... */ }
}
```
```

> **No markdown headings in the body.** The rollup wraps each changeset
> under its own heading; any `#`/`##`/`###` you add will break changelog
> extraction. Use `**bold**` for emphasis instead.

#### Frontmatter fields

| Field         | Required | Notes                                              |
|---------------|----------|----------------------------------------------------|
| `type`        | yes      | Conventional commit type. Append `!` if breaking. |
| `description` | yes      | One-line summary, written for users.               |
| `related_prs` | no       | List of related PR numbers, e.g. `[100, 101]`.     |

#### Body

The body is optional but strongly encouraged for `feat`, `fix`, and any
breaking change. It is rendered into the changelog under the entry's heading,
so write it in the voice you want users to read at release time.

### Content Guidance

- **Write for users, not reviewers.** Describe the user-visible effect, not
  the internal mechanism. "add LRU eviction policy" beats "refactor cache
  module to use trait objects".
- **One changeset per user-visible change.** A PR may include several
  changesets if it ships multiple independent changes (rare).
- **Breaking changes must include migration steps.** Show before/after code.
- **No internal jargon.** Avoid file paths, struct names, or PR numbers in
  the description — they leak implementation detail into the changelog.
- **Match the breaking flag.** If the PR title is `feat!:`, the changeset
  `type` must also end in `!`. CI enforces this.

### Examples

Feature with body:

```markdown
---
type: feat
description: add TTL support for cache entries
---

Cache entries can now have an optional TTL that automatically expires them
after the specified duration. Pass `Cache::with_ttl(Duration::from_secs(60))`
when constructing the cache.
```

Bug fix:

```markdown
---
type: fix
description: handle concurrent access correctly
related_prs: [123]
---

Fixes a race condition when multiple tasks read and write the same key.
```

Breaking change:

```markdown
---
type: refactor!
description: rename `error_metadata` to `error_info`
---

**Migration:** replace all calls to `error_metadata()` with `error_info()`.
The signature is unchanged.
```

Documentation-only (no body needed):

```markdown
---
type: docs
description: add examples for custom serializers
---
```

### Previewing the Changelog

Before pushing, preview how your changeset will render:

```sh
just changeset-preview apollo-cache
```

### When a Changeset Is Not Needed

Tick **No changeset required** in the PR description only when the PR truly
does not affect any library crate's users. Valid reasons:

- CI/workflow-only changes
- Internal tooling that does not surface to consumers
- Repo-level documentation (this file, root `README.md`)
- Dependency updates that consumers don't see, such as bumping a dependency
  used only internally

Anything that changes a crate's public API, runtime behaviour, MSRV, or
feature flags **needs a changeset**, even if the change feels small. This
includes a dependency update that consumers see: for example, moving a
dependency whose types appear in the crate's public API to a new major
version. CI skips the changeset check for PRs titled `chore(deps)` or
`fix(deps)`, so add the changeset yourself when one is needed.

## Pull Requests

### Opening a PR

Push your branch and open a PR with `gh pr create`:

```sh
git push -u origin <branch>

# Opens an editor pre-populated with the template
gh pr create

# Or pass title and body inline
gh pr create \
  --title 'feat(apollo-cache): add LRU eviction policy' \
  --body-file .github/PULL_REQUEST_TEMPLATE.md
```

The `--fill` flag will reuse your last commit message as the title and body —
useful for single-commit PRs, but you should still edit the body to populate
the template sections.

### Title

The PR title must be a single conventional commit line. CI validates the
format and uses it as the squash commit.

```
feat(apollo-cache): add LRU eviction policy
fix(apollo-http-server-telemetry)!: change Layer return type to Result
```

### Body

**Less is more.** A good PR body is the shortest thing that lets the
reviewer do a better job than they could from the diff alone. The template
(`.github/PULL_REQUEST_TEMPLATE.md`) is intentionally minimal — add prose
only when one of the items below genuinely applies.

Plain paragraphs are fine. When the body is large enough to warrant
structure, the conventional headings `## Change`, `## Impact`, and
`## Review Strategy` work well (see examples below) — but never include an
empty heading or leftover HTML-comment prompts.

The body is the author's framing, not a diff summary. If an agent is
helping, ask it to take your words verbatim and lightly fit them to a
template; do not accept a body the agent generated from the diff alone.

#### What to include

- **What changed.** The user-visible behaviour and how a caller uses it.
  Lead with this. Repeating what the changeset says is fine; the changeset
  speaks to users at release time, the body to the reviewer.
- **The *why*.** What problem does this solve, what constraint forced this
  approach, what alternative was rejected and why? Add it sparingly — skip
  it when the title plus a one-line link to the related issue is enough.
- **Breaking changes.** Migration notes for callers, with before/after
  examples. Must match the `!` in the title and the changeset frontmatter.
- **Non-obvious impact.** Performance characteristics, locking behaviour,
  security-relevant surface changes — only when the reviewer would
  otherwise miss it.
- **Reading order.** When the commit sequence is hard to follow — e.g.
  "review commit 2 first, the rest is mechanical rename" or "start at
  `RedisClient::new`". Do not restate that tests exist or that the reviewer
  should look at the diff.
- **Caveats and open questions.** Things you weren't sure about, hedges,
  follow-up ideas. Be honest about what you didn't check.

#### Avoid defensive negatives

Sentences that announce the absence of a problem nobody raised introduce
doubt where there wasn't any and bury the parts of the body that matter.
Drop them — from PR bodies, commit messages, changesets, rustdoc, and code
comments.

- *"Additive."*, *"Net-new."*, *"Net-new crate."* — the changeset type
  already says minor-not-major. Describe what users gain instead.
- *"Loosens generic type bounds, so it's not a breaking change."* — the
  absence of `!` in the title and the changeset's patch/minor type already
  convey this.
- *"No backwards-compatibility issues."*, *"No semver impact."*, *"No MSRV
  bump."* — same reason.
- *"No additional configuration needed."*, *"No new dependencies."* —
  describe what was added; the unchanged surface is implicit.

Acceptable only when omitting the statement would leave a *reasonable*
reader genuinely wondering — e.g. *"No migration required"* for a change
that resembles ones that historically required migration. When in doubt,
omit.

#### No Jira keys in the body

The Jira ↔ GitHub connector handles linkage via the branch name; you do
not need to embed `RR-XXX` (or commented-out `<!-- [RR-XXX] -->`) in the
PR body. Keys mean nothing to anyone reading the PR a year later and rot
as projects move. Link the related GitHub issue if there's discussion
worth pointing at; otherwise leave the body free of internal references.

#### Changeset checkbox

Tick **No changeset required** only when the criteria in the "When a
Changeset Is Not Needed" section above apply.

Tick **Not a breaking change** only when `cargo-semver-checks` reports a
false positive (e.g., a moved item that is re-exported at the same path).
Explain in the body why it is a false positive.

Tick **Behavioral breaking change** for a title carrying `!` when
`cargo-semver-checks` finds no API-breaking change, because the break is in
runtime behavior instead — a default that changed, or a validation rule
that now rejects input it used to accept. Explain in the body what breaks
for an existing caller.

#### Examples

A small fix that the title already explains — no headings, one paragraph
of honest context:

> **Title:** `fix(apollo-http-client): propagate readiness from underlying connector`
>
> I don't think the hyper connectors actually *exercise* backpressure, but
> this way they *could*.

A medium PR with sharp Impact and a real question for the reviewer:

> **Title:** `feat(apollo-qos)!: add metric counting rate/concurrency limiting results`
>
> ## Change
> Introduce the `apollo.platform.qos.limits.requests` metric, a counter with
> attributes `limit.kind`, `limit.scope`, `limit.status`.
>
> ## Impact
> apollo-qos now depends on telemetry crates. **Breaking:** users must
> provide a scope name to the `RateLimitLayer` and `ConcurrencyLimitLayer`.
>
> ## Review Strategy
> Be critical about the naming. Should rate limits and concurrency limits
> use the same metric, or separate?

An anti-example — a body that is just the template untouched. This adds
noise without information; delete the headings instead.

> ## Change
> `<!-- Describe what this PR changes and why. -->`
>
> ## Impact
> `<!-- Who is affected by this change? -->`
>
> ## Review Strategy
> `<!-- Help reviewers understand how to approach this PR. -->`

### Validating Before Pushing

```sh
# Format, clippy, build, test, doc — same checks CI runs
just ci

# Conventional commit lint
just lint-commits

# Title, body, and changeset checks for the current branch
just pr-check
```

### Size

- Aim for PRs that a reviewer can absorb in one sitting.
- If a plan exceeds roughly five commits or touches multiple unrelated
  areas, split it into multiple PRs.
- Keep refactors in their own commits; if substantial, in their own PR.

## Redis Test Servers

Provision pinned Redis, Valkey and Toxiproxy binaries for `apollo-redis-test`,
the harness that runs real servers as local processes. Existing integration
tests still use Docker. Install the binaries and check that they run with:

```sh
just redis-test-servers
```

On a clean macOS or Linux machine this needs [mise](https://mise.jdx.dev),
a C compiler and `make` (Xcode Command Line Tools on macOS,
`build-essential` on Debian/Ubuntu). The first run builds Redis and Valkey
from source, which takes one to three minutes; later runs reuse the builds.

Each version is pinned in one place:

- **Redis** and **Toxiproxy**: `mise.toml`. mise installs them and puts
  them on `PATH` when mise is activated.
- **Valkey**: `valkey_version` and `valkey_sha256` in
  `build/just/redis-test.just`. Valkey is not in the mise registry, so
  `just valkey-server` builds the source release into the user cache
  directory and prints the binary's path. To upgrade, take the tarball's
  checksum from [valkey-hashes](https://github.com/valkey-io/valkey-hashes);
  a download that does not match fails with an error naming the tarball.

The harness chooses binaries from these environment variables, falling back
to `PATH`. Toxiproxy is provisioned for the harness's planned network faults.

| Variable                      | Path to                           | Fallback                                |
|-------------------------------|-----------------------------------|-----------------------------------------|
| `APOLLO_REDIS_TEST_SERVER`    | `redis-server` or `valkey-server` | `redis-server`, then `valkey-server`    |
| `APOLLO_REDIS_TEST_TOXIPROXY` | `toxiproxy-server`                | `toxiproxy-server`                      |

Run the harness tests against Valkey instead of Redis with:

```sh
APOLLO_REDIS_TEST_SERVER="$(just valkey-server)" cargo test -p apollo-redis-test
```

## Further Reading

- [Changesets](./apollo-build-tools/book/src/changesets.md) — full format
  reference and rollup behaviour.
- [Conventional Commits](./apollo-build-tools/book/src/conventional-commits.md)
  — version-bump rules and CI enforcement.
- [PR Validation](./apollo-build-tools/book/src/pr-validation.md) — what CI
  checks and how to fix failures.
- [Release Process](./apollo-build-tools/book/src/release-process.md) — how
  changesets become releases.
