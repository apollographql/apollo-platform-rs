# CLI Reference

Complete reference for all apollo-build-tools commands.

## Global Options

```
apollo-build-tools [OPTIONS] <COMMAND>

Options:
  --workspace <PATH>  Path to workspace root (defaults to current directory)
  -h, --help          Print help
```

## Questions and the flags that answer them

A command asks its questions only when standard input and standard error are both
terminals, `CI` isn't set and `--ci` isn't passed. Every question has a flag or
argument that answers it, so a script gets exactly what a person giving the same
answers would:

| Question | Answered by |
|---|---|
| Which crate | `<CRATE>` |
| Which release | `<BRANCH>` |
| Include a related crate with unreleased changes | `--include <CRATE>` or `--exclude <CRATE>` |
| Each crate's version bump | `--bump [CRATE=]LEVEL` (`patch`, `minor` or `major`), `--exclude <CRATE>` to leave an optional crate out, or `--version X.Y.Z` for the crate being released |
| Confirm before changing anything | `--yes` |

`--yes` also takes the default answer to every question that has one: the bump each crate
suggests, every related crate included, and crates never released before left out. It
never answers a question without a default, such as which crate or which release.

When a command can't ask (no terminal, `CI` set or `--ci` passed), each question needs
its flag, or `--yes` for one with a default. Otherwise it fails with exit code 1 and lists
the missing flags, for example:

```text
Can't ask here, so pass --include apollo-cache-derive or --exclude apollo-cache-derive, --bump apollo-cache-derive=<patch|minor|major> or --exclude apollo-cache-derive, --bump apollo-cache=<patch|minor|major>
  help: Or pass --yes to accept the answer each question suggests.
```

## Output

Progress and errors go to stderr. Commands that only read (`release plan`, `policy check`
and `info crates`) print their result on stdout. With `--json`, stdout carries exactly one JSON
document and nothing else, so it can be piped into another tool. Commands that change
something (`release start`, `release rc`, `release ship`, `release abort` and
`policy apply`) write nothing to stdout. `--json` is available on `release plan`,
`policy check` and `info crates`.

## Commands Overview

| Command | Description |
|---------|-------------|
| `release` | Release management (planning, branch workflow) |
| `changeset` | Changeset management (new, list, preview, rollup) |
| `check` | Validation commands (commits, PR, release) |
| `info` | Workspace information (crates, deps, changelog, select) |
| `policy` | Repository rules (check the live GitHub rules against `config.toml`, and apply it) |
| `pr` | Pull request creation |

---

## Release Commands

### release plan

Generate a release plan for a crate.

```bash
apollo-build-tools release plan <CRATE> [OPTIONS]
```

**Arguments:**
- `<CRATE>` - The crate to release (asked for in a terminal if not specified)

**Options:**
- `--json` - Print the plan as one JSON document on stdout. Its shape may change between versions.
- `--diff` - Show the `Cargo.toml` changes the release would make. Can't be combined with `--json`.
- `--version`, `--bump`, `--include`, `--exclude`, `--yes` - Answer the plan's
  [questions](#questions-and-the-flags-that-answer-them), as for `release start`

It asks the same questions as `release start` and shows the plan those answers give.
When the crate has no changes since its last release, it says so and exits 0; with
`--json` it still prints the plan, with `primary_has_changes` set to `false`.

---

### release start

Start a release. The command picks the release's name, `release/<adjective>-<noun>`,
and dispatches the `release-prep.yml` workflow with its slug, which creates the release
branch, the prep branch and the prep PR.
It runs the [release preflight](#release-preflight) first.

```bash
apollo-build-tools release start <CRATE> [OPTIONS]
```

**Arguments:**
- `<CRATE>` - The crate to release (asked for in a terminal if not specified)

**Options:**
- `--dry-run` - Show what would be released without dispatching the workflow
- `--version <X.Y.Z>` - Release the crate at this version instead of asking for each crate's bump
- `--git-ref <REF>` - Git ref to create the release from (default: the trunk, [`branches.trunk`](configuration.md#release-settings-build-toolsconfigtoml))
- `--force` - Release even if the crate has no changes since its last release
- `--bump <[CRATE=]LEVEL>` - Bump a crate by `patch`, `minor` or `major`. Without `CRATE=`, the crate being released. Repeat for each crate.
- `--include <CRATE>` - Include a related crate that has unreleased changes. Repeat for each crate.
- `--exclude <CRATE>` - Leave out a related crate, or a crate the release could otherwise skip. Repeat for each crate.
- `--yes` - Accept each question's default answer and start without asking for confirmation

**Questions it asks:** which related crates (crates the release depends on, or whose
names start with `<CRATE>-`) to include, then the bump for each crate in the release.
A bump can add or remove crates: a pre-1.0 minor bump brings in the crates that depend
on it. Without a terminal, or in CI, every question needs its flag, and starting needs `--yes`
unless `--dry-run` is passed:

```bash
apollo-build-tools release start apollo-cache \
  --include apollo-cache-derive --bump minor --bump apollo-cache-derive=patch --yes
```

**What the workflow creates:**
- `release/jolly-farmer` - Main release branch
- `release/jolly-farmer-prep` - Prep branch with rollup changelog and version bump
- PR from `release/jolly-farmer-prep` to `release/jolly-farmer`

**Example - releasing from a specific tag:**
```bash
apollo-build-tools release start apollo-errors --git-ref v1.0.0 --version 1.0.1
```

---

### release rc

Trigger the RC workflow to create and tag an RC release.

```bash
apollo-build-tools release rc [BRANCH] [OPTIONS]
```

**Arguments:**
- `[BRANCH]` - Release branch name (e.g., `release/jolly-farmer`). The `-rc` suffix is handled automatically. Asked for in a terminal if not specified.

**Options:**
- `--dry-run` - Show what would happen without triggering the workflow

**Interactive selection:**

When run without arguments, shows all release branches with their RC status:
- `release/jolly-farmer (rc.2 exists)` - Has existing RC releases
- `release/jolly-farmer (no RC yet)` - No RC created yet

**What the `release-rc.yml` workflow does:**
1. Creates (or recreates) the RC branch from the release branch
2. Updates Cargo.toml versions to the next RC, `-rc.N` by default ([`[prerelease]`](configuration.md#release-settings-build-toolsconfigtoml))
3. Rolls up changelogs
4. Runs CI on the RC branch
5. **Only if CI passes**: Creates and pushes RC tags (e.g., `apollo-errors@0.1.0-rc.1`)

**Example:**
```bash
# Select a release interactively and trigger RC workflow
apollo-build-tools release rc

# Trigger RC for a specific release
apollo-build-tools release rc release/jolly-farmer
```

---

### release ship

Ship a release by triggering the ship workflow after the prep PR is merged.
It runs the [release preflight](#release-preflight) first.

```bash
apollo-build-tools release ship [BRANCH] [OPTIONS]
```

**Arguments:**
- `[BRANCH]` - Release branch name (e.g., `release/jolly-farmer`). Asked for in a terminal if not specified.

**Options:**
- `--dry-run` - Show what would happen without triggering the workflow

**What it does:**
1. Checks if the prep PR has been merged. If it hasn't, it refuses with exit code 2 and
   the guard code `prep_not_merged`.
2. If merged, dispatches the `release-ship.yml` workflow with the release's slug
3. The workflow will create tags, run CI, and create GitHub releases

**Interactive selection:**

When run without arguments, shows all release branches with their status:
- `✓ merged` - Prep PR merged, ready to ship
- `○ PR open` - Prep PR still open, needs to be merged first
- `? no PR` - No PR found for the prep branch

---

### Release preflight

Release planning reads the conventional commit subjects on the trunk, and CI validates
PR titles, so they agree only when every PR is squash-merged with its title as the commit
title. Before `release start` and `release ship` change anything, they check the
repository's GitHub rules with your `gh` login, as `policy check` would.

They refuse, with exit code 2 and the guard code `policy_drift`, when:
- `allow_merge_commit` or `allow_rebase_merge` is on, or `squash_merge_commit_title`
  isn't `PR_TITLE`, whatever `config.toml`'s `[policy]` section says
- the rules for the trunk or the release branch allow a merge method other than squash

Anything else that differs from `config.toml`'s `[policy]` section, or that your token
can't read, is a warning, and the command carries on. That includes bypass entries GitHub
hides from your token, which never refuse a release. When REST leaves out a merge setting,
it's read through GraphQL, so a read-only token still checks the settings releases need.
Without `config.toml` or its `[policy]` section, the preflight is skipped with a warning.
A leftover `.release.toml` or `build/build-tools/repository.toml` is still an error, as it
is for `policy check`.

To fix a refusal, change the setting in the repository's settings, or have an admin run
[`policy apply`](#policy-apply).

---

### release abort

Abort an in-progress release by deleting all associated branches.

```bash
apollo-build-tools release abort [BRANCH] [OPTIONS]
```

**Arguments:**
- `[BRANCH]` - Release branch name (e.g., `release/jolly-farmer`). Asked for in a terminal if not specified.

**Options:**
- `--dry-run` - Show what would be deleted without making changes
- `--yes` - Delete the branches without asking. Without a terminal, or in CI, `release abort` needs it unless `--dry-run` is passed.

**What it does:**
1. Deletes the main release branch (`release/jolly-farmer`)
2. Deletes the RC branch (`release/jolly-farmer-rc`)
3. Deletes the prep branch (`release/jolly-farmer-prep`)
4. Any open PRs associated with these branches are automatically closed by GitHub

A branch under [`branches.long_lived_prefix`](configuration.md) (`lts/` by default) is a
long-lived line: `release abort` refuses it with exit code 2 (`long_lived_branch`) and
deletes nothing.

---

### release ci (CI only)

The steps the release workflows run are grouped under `release ci`, which
`release --help` doesn't list. They have no stability promise beyond the workflows in
the same repository.

| Command | Run by | Does |
|---|---|---|
| `release ci prep` | `release-prep.yml` | Writes the manifest, then creates or updates the prep branch and PR |
| `release ci manifest` | `release-prep.yml` | Outputs the release's crate list for the workflow |
| `release ci external-deps` | `release-prep.yml` | Publishes external git dependencies to the private registry |
| `release ci rc-build` | `release-rc.yml` | Builds the RC branch and outputs the commit it pushed |
| `release ci rc-tag --commit SHA` | `release-rc.yml` | Tags exactly that commit |
| `release ci tag [--push]` | `release-ship.yml` | Creates the final tags |
| `release ci crates-publish` | `release-rc.yml`, `release-ship.yml` | Publishes the release's crates, skipping versions already published |
| `release ci github-release` | `release-ship.yml` | Creates the GitHub releases |
| `release ci merge-back` | `release-ship.yml` | Opens the PR that merges the release back into the trunk, and records the commit it pushed |
| `release ci land BRANCH` | `release-merge-back.yml` | Merges the merge-back PR once the trunk's required checks pass on that commit |
| `release ci notify` | `release-ship.yml` | Posts the Slack notification |
| `release ci cleanup BRANCH` | `release-cleanup.yml` | Deletes a finished release's branches |

---

### release ci land (CI only)

Merge the merge-back PR once the trunk's required checks pass on the commit the
release app pushed. `release-merge-back.yml` runs it whenever a check finishes on a
`reconcile/<name>` branch, and it can be dispatched by hand.

```bash
apollo-build-tools release ci land release/jolly-farmer
```

`release ci merge-back` records the commit it pushes with a `Release: merge-back` check
run. Only the app that created a check run can change it, so the record shows which
commit the release app vouches for. `land` merges only that commit, squashing it with the
PR title and pinning the merge to it, so GitHub refuses the merge if anything was pushed
after `land` read the head.

| Situation | What `land` does | Exit |
|---|---|---|
| Required checks passed on the release app's commit | merges the PR | 0 |
| A required check is still running | waits; the next finished check runs `land` again | 0 |
| The head isn't the release app's commit: a person pushed | leaves the PR for normal review | 0 |
| The head moved while `land` checked it | merges nothing; the run for the new head decides | 0 |
| No open merge-back PR | nothing | 0 |
| A required check failed | names the failed checks and what to do next | 2 (`checks_failed`) |
| The PR conflicts with the trunk | says how to resolve it | 2 (`merge_back_conflicted`) |
| GitHub refuses the merge for another reason | prints GitHub's message | 1 |

The release app needs Checks: write to record the commit and Contents: write to merge it.
[GitHub Actions](github-actions.md#the-release-app) lists every permission a release needs,
which the Release Ship workflow checks before it publishes. The app needs the trunk's
review bypass, but not a bypass of its required checks: `land` waits for those.

`merge-back` records only commits it built from the release branch. When it resumes a
`reconcile/<name>` branch someone else pushed, such as after resolving a conflict by hand,
it opens the PR without a record, and the PR needs normal review.

---

### release ci cleanup (CI only)

Delete a finished release's branches on origin once its merge-back PR has merged.
`release-cleanup.yml` runs it when a PR from `reconcile/<name>` merges.

```bash
apollo-build-tools release ci cleanup release/jolly-farmer
```

It deletes the release branch, its `-prep` and `-rc` branches and the merge-back branch
`reconcile/jolly-farmer`, but only those whose commits nothing would lose:

| Branch | Deleted when |
|---|---|
| `release/jolly-farmer` | every commit on it is reachable from one of the release's final tags or the trunk |
| `release/jolly-farmer-rc` | every commit on it is reachable from one of the release's RC or final tags or the trunk |
| `release/jolly-farmer-prep`, `reconcile/jolly-farmer` | its most recent PR merged, and the branch hasn't moved since; otherwise as for the release branch |

The release's tags are the ones named in the release branch's `.release.json`, or the RC
branch's when the release branch is already gone.

- **Kept branches.** Any other branch is kept. Cleanup deletes the rest, then exits 2
  (`unreleased_commits`), listing each kept branch with the commits no tag covers, such as
  a fix pushed after the release shipped. Ship those commits in a release, or discard them
  with `release abort`. If a delete also fails, cleanup exits 1 with an error naming the
  branches it couldn't delete, followed by the same list of kept branches.
- **Running it again.** A branch that is already gone counts as deleted, so a second run
  deletes nothing and succeeds.
- **Long-lived lines.** It never deletes a branch under `branches.long_lived_prefix`, even
  when named, and exits 2 (`long_lived_branch`) instead.

---

### release ci prep (CI only)

Update the prep branch from the release branch's current state, run from the release branch.
**Used by CI.**

```bash
apollo-build-tools release ci prep [OPTIONS]
```

**Options:**
- `--releases <RELEASES>` - Crates to release, as comma-separated `crate@version` with the
  primary first. Needed on the first run; later runs read the manifest on the branch
- `--create-pr` - Create or update the prep PR after updating the branch
- `--dry-run` - Preview changes without making them

**What it does:**
1. Creates or updates the prep branch from the release branch
2. Bumps versions to final (removes any `-rc` suffix)
3. Rolls up changesets into CHANGELOG.md
4. Converts path dependencies based on publish strategy:
   - `git`: Uses git+tag format (requires `--repo-url`)
   - `crates-io`: Uses version-only format
   - `registry`: Uses registry format (requires `--registry-name`)
5. Smart-merges changelog if the prep branch already exists (preserves edits)

---

### release ci tag (CI only)

Create git tags for a release. **Used by CI.**

```bash
apollo-build-tools release ci tag [BRANCH] [OPTIONS]
```

**Arguments:**
- `[BRANCH]` - Release branch name (detected from current checkout if not specified)

**Options:**
- `--push` - Push tags to remote after creating them (default: local only)
- `--dry-run` - Show what would happen without making changes

**What it does:**
1. Creates git tags for all crates in the release
2. With `--push`, pushes the tags to the remote repository

---

## Changeset Commands

### changeset list

List pending changesets.

```bash
apollo-build-tools changeset list [CRATE]
```

**Arguments:**
- `[CRATE]` - Crate to list changesets for (asked for in a terminal if not specified)

---

### changeset preview

Preview what the changelog will look like after rollup.

```bash
apollo-build-tools changeset preview [CRATE] [OPTIONS]
```

**Arguments:**
- `[CRATE]` - Crate to preview (asked for in a terminal if not specified)

**Options:**
- `--version <VERSION>` - Version for the changelog header (default: Unreleased)

---

### changeset rollup (CI only)

Roll up changeset entries into CHANGELOG.md. **Used by CI.**

```bash
apollo-build-tools changeset rollup [CRATE] [OPTIONS]
```

**Arguments:**
- `[CRATE]` - Crate to rollup (asked for in a terminal if not specified)

**Options:**
- `--version <VERSION>` - Version for the changelog header (required)
- `--dry-run` - Preview without modifying files

---

## Check Commands

### check commits

Validate commits follow conventional commit format.

```bash
apollo-build-tools check commits [OPTIONS]
```

**Options:**
- `--base <REF>` - Base ref to compare against (default: the trunk on `origin`, such as `origin/main`)

---

### check pr

Validate PR title, body, and changesets.

```bash
apollo-build-tools check pr [PR_NUMBER] [OPTIONS]
```

**Arguments:**
- `[PR_NUMBER]` - PR number to validate (uses current branch's PR if not specified)

**Options:**
- `--crate-path <PATH>` - Path to the crate being changed (for semver checking)
- `--title` - Validate PR title (conventional commit format)
- `--body` - Validate PR body (required sections)
- `--changesets` - Validate changeset files exist for changed crates
- `--no-unprocessed-changesets` - Validate no unprocessed changesets remain (for release PRs)
- `--changelogs` - Validate the release's section of each changed CHANGELOG.md (for release PRs)

At least one validation flag must be specified.

**What it validates:**

1. **Title** - Follows conventional commit format, breaking flag matches semver
2. **Body** - Contains required sections (Change, Impact, Review Strategy)
3. **Changesets** - Exist for changed crates, valid format, breaking flag matches title, body is safe to copy into CHANGELOG.md
4. **No Unprocessed Changesets** - For release PRs, ensures all changesets have been rolled up
5. **Changelogs** - For release PRs, the release's section of each changed CHANGELOG.md has no unclosed code blocks or Mermaid diagrams

**Examples:**

```bash
# Regular PR: validate title and changesets
apollo-build-tools check pr 123 --title --changesets

# Release PR: validate title, no unprocessed changesets and changelogs
apollo-build-tools check pr 123 --title --no-unprocessed-changesets --changelogs

# Full validation: title, body, and changesets
apollo-build-tools check pr 123 --title --body --changesets
```

**Bypass:**

Add `- [x] No changeset required` to PR description to skip changeset validation.

---

## Policy Commands

### policy check

Compare the repository's live GitHub rules with the rules declared in
`.build-tools/config.toml` and list every difference. It reads the merge
settings, the repository rulesets and who may bypass them, classic branch
protection, the repository Actions variables the file declares, and the check
runs and commit statuses on recent PRs. It changes nothing.

The rules live under `[policy]`: `[policy.settings]` for the merge settings,
`[policy.checks.<group>]` for check groups, `[[policy.ruleset]]` for each
ruleset and `[policy.variables]` for repository Actions variables. The accounts
the rules name are in `[actors.*]` at the top level. `policy check` fails if the
file or its `[policy]` section is missing. An unknown key is an error that names
its full path, such as `policy.ruleset[1].foo`. The tool refuses to run while
`build/build-tools/repository.toml`, where the rules used to live, still exists.

```bash
apollo-build-tools policy check [--json]
```

**Options:**
- `--json` - Print `{ "result", "items", "unverified" }`, where `result` is `clean`, `drift` or `partial` (see below)

**What counts as drift:**

1. A managed setting with a different value
2. A declared ruleset that is missing (one item, expected `"declared"`, actual `"missing"`) or differs, including a bypass entry that is missing, extra, or has a different mode
3. A rule or rule option in a live ruleset that the file has no key for, such as required signatures
4. A repository ruleset the file doesn't declare, listed with everything it turns on and everyone who may bypass it
5. Classic branch protection on a branch a declared ruleset covers
6. A variable in `[policy.variables]` that isn't set or has a different value
7. A required check that hasn't reported, from its app, on any of the last 10 PR heads into a branch pattern that requires it

**Variables:** each key in `[policy.variables]` is a repository Actions variable,
and its value is the text to set, or `{ actor = "<name>" }` for that actor's `login`.
Variable names use letters, digits and underscores, and can't start with a digit or
`GITHUB_`. GitHub ignores their case, so two names that differ only in case are an
error. A text value can't be empty, and an actor it names must be declared with a
`login`. Variables the file doesn't declare are never read or changed.

```toml
[policy.variables]
# release-prep.yml skips pushes from this account.
RELEASE_BOT_LOGIN = { actor = "release-app" }
```

**Required checks:** a ruleset's `required_checks` names one check group, or a
list of them when its checks come from more than one app:

```toml
[policy.checks.actions]
app = "github-actions"
names = ["Test (linux)", "Test (macos)", "Validate PR"]

[policy.checks.codecov]
app = "codecov"
names = ["codecov/patch", "codecov/project"]

[[policy.ruleset]]
name = "trunk: merge gate"
branches = ["~DEFAULT_BRANCH"]
required_checks = ["actions", "codecov"]
```

The ruleset must require every name in those groups, each from its group's
`app`. A required check has run when one of the PR heads shows it as a check run
from that app, or as a commit status with that context. A commit status carries
no app ID, so a status counts for an app when its creator is the app's bot
account (`codecov[bot]` for `codecov`). A status with no creator counts whoever
posted it, since there's nothing to match. Commit statuses are read only for
checks that no PR head shows as a check run.

Items marked critical are the ones the release commands depend on: the merge-commit,
rebase and squash-title settings, and the merge methods a ruleset allows, including a
missing ruleset that declares merge methods.

**JSON output:** each item in `items` names what differs in `name` (a setting,
ruleset, branch, variable or required check) and, for a part of a ruleset, the
part in `field`. `field` is `null` when the whole item differs, such as a missing
ruleset:

```json
{
  "result": "drift",
  "items": [
    { "kind": "ruleset", "name": "trunk: merge gate", "field": null,
      "expected": "declared", "actual": "missing", "critical": true },
    { "kind": "ruleset", "name": "release branches", "field": "bypass deploy keys",
      "expected": null, "actual": "always", "critical": false }
  ],
  "unverified": [
    { "item": "ruleset \"trunk: review\" bypass entry dependency-bot (exempt)",
      "permission": "Administration: write", "hidden_bypass": true },
    { "item": "variable RELEASE_BOT_LOGIN", "permission": "Variables: read",
      "hidden_bypass": false }
  ]
}
```

Each unverified item names the permission that would let the token read it.
`hidden_bypass` is `true` only for a bypass entry GitHub hides (see **Hidden bypass
lists** below).

**Bypass actors:** `policy check` looks up each actor in `[actors.*]` to find the ID
GitHub's bypass lists use. A private app, such as the release app, can be looked up
only with a token that can see it, so give its app ID in the file and no lookup is
made:

```toml
[actors.release-app]
login = "apollo-marvin[bot]"
bypass = { app = "apollo-marvin", id = 2990044 }
```

When an actor can't be looked up, the rest of each bypass list naming it is still
compared. The actor can only be a live entry of its own kind (app, team or user)
that no other declared actor matches, so only those entries, and the actor, are
listed as unverified. If no such entry is left, the actor is reported as missing.
Deploy keys, roles and every other entry are compared as usual.

**Bypassing required checks:** any ruleset may list declared actors as bypasses,
including one that holds the trunk's required checks, so the file decides who can
skip them. For example, the config below lets only admins skip them, in
`pull_request` mode: an admin can merge a PR while a required check is broken, but
can't push to the trunk directly, force-push it or delete it.

```toml
[actors.admins]
bypass = { role = "admin" }

[[policy.ruleset]]
name = "trunk: merge gate"
branches = ["~DEFAULT_BRANCH"]
required_checks = ["actions", "codecov"]
bypass = [{ actor = "admins", mode = "pull_request" }]
```

A bypass covers every rule in its ruleset. Mode `always` also lets the actor push
to the branch directly, and on a ruleset that also requires approvals, such as
one for release branches, the bypass also merges a PR without an approval.
Keep required approvals in a separate ruleset if the actor must still get a
review.

**Extra approval for Copilot PRs:** `copilot_extra_approval` sets GitHub's rule
[Additional approval for unattributed Copilot pull requests](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets#additional-approval-for-unattributed-copilot-pull-requests).
When it's `true`, a PR that Copilot opens under its own identity needs one more
approval than `required_approvals`. The rule is in public preview, and it has no
effect on a ruleset that requires 0 approvals.

GitHub turns the rule on by default, and `policy apply` sends it only when the key
is set. A ruleset with `merge_methods` that leaves the key out is therefore reported
as drift after every apply, so set it on every such ruleset, to `false` where no
approvals are required:

```toml
[[policy.ruleset]]
name = "trunk: merge gate"
branches = ["~DEFAULT_BRANCH"]
merge_methods = ["squash"]
copilot_extra_approval = false

[[policy.ruleset]]
name = "trunk: review"
branches = ["~DEFAULT_BRANCH"]
merge_methods = ["squash"]
required_approvals = 1
copilot_extra_approval = true
```

Setting the key requires `merge_methods`.

**Exit codes:** 0 when the repository matches, 1 on an error, and 2 on drift.

In CI, when `CI` is set or `--ci` is passed, each drifted item is also a warning
annotation on the run, on one line, such as
`drift: ruleset "release RC branches" restrict_updates: expected true, actual false`.

**Items it can't read** are listed as unverified, each with the permission that would let
the token read it, and don't change the exit code: `result` is `partial` and the check
passes. In CI, when `CI` is set or `--ci` is passed, each one is also a warning
annotation on the run. Grant the permission named, or run it with an admin's `gh` login,
to check them.

**Permissions:** Administration: read (rulesets and classic protection), Contents: read
(to list protected branches), Variables: read, Checks: read, Commit statuses: read,
Pull requests: read, Metadata: read, and the organization permission Members: read to
look up teams. Two things need write access to read in full:

- **Merge settings:** GitHub's REST API returns them only to a token with
  Contents: write. When REST leaves one out, `policy check` reads it through GraphQL,
  which returns the same values with read access. A setting neither returns is
  unverified and needs Contents: write.
- **Bypass lists:** GitHub returns a ruleset's bypass list only to a token with
  Administration: write. Without it the list is hidden; see below.

`GITHUB_TOKEN` can't be granted Administration: read, so CI needs an app token. A
check group app the token can't look up is listed as unverified, along with the
required checks of every ruleset that uses it.

**Hidden bypass lists:** when GitHub hides a ruleset's bypass list, `policy check`
still reads how many entries it has, and how the token's own account may bypass the
ruleset. For each declared ruleset with a hidden list, it:

1. compares the entry count with the number of entries the file declares. A
   difference is drift, with field `bypass count`.
2. compares the token's own bypass with the release app's declared mode, when the
   token belongs to the release app: its login matches `actors.release-app.login`
   once a trailing `[bot]` is removed from both, so `apollo-marvin` and
   `apollo-marvin[bot]` both match. If GitHub doesn't return the token's login,
   the token isn't treated as the release app.
   `always`, `pull_request` and `exempt` must match, and a release app the ruleset
   doesn't list must have no bypass. A difference is drift, with field
   `bypass release-app`. For any other token, such as a maintainer's, the release
   app's entry isn't compared.
3. lists each declared entry these don't account for as unverified, needing
   Administration: write, for example `ruleset "trunk: review" bypass entry
   dependency-bot (exempt)`. A list is fully verified when it's empty, or holds only
   the release app and the token is the release app's.

If the entry count can't be read either, the whole bypass list is unverified, needing
Administration: read.

A change that keeps the count the same, such as swapping one entry for another or
changing the mode of an entry other than the release app's, needs a run with
Administration: write to detect.

**Running it in CI:** the `Repository rules` workflow runs `policy check` on
weekdays, on demand, and on PRs into `main` that change `config.toml` or a
workflow. It uses the release app, through the repository variable
`AUTOMATION_APP_CLIENT_ID` and the repository secret `AUTOMATION_APP_PRIVATE_KEY`
that the release workflows also use. The token it mints is limited to the read
permissions above, without Members: read, so add `permission-members: read` to
the workflow's token step if `config.toml` names a team.

Drift doesn't fail the job. Each drifted item is a warning annotation on the run,
naming the setting or ruleset, the field, and the expected and actual values. One
more warning, also written to the run summary, says that an admin brings the rules
into line by running `apollo-build-tools policy apply --prune` locally from `main`.
A PR that changes `config.toml` drifts until it merges and an admin applies it, so
failing there would mark every such PR, and `main` until the apply, red. An error,
such as an invalid `config.toml` or a GitHub request that fails, still fails the job.

The release app is never given Administration: write, since the CI token could then
change the rules it checks. So the bypass entries CI can't identify show as warnings on
the run, and an admin running `policy check` locally verifies them.

Until the variable is set, the job skips the check, passes, and leaves a warning
naming what's missing.

### policy apply

Change the repository's live GitHub rules to match the `[policy]` section of
`.build-tools/config.toml`. It compares them as `policy check` does, prints the
changes, asks for confirmation, then makes them with your `gh` login.

```bash
apollo-build-tools policy apply [--dry-run] [--yes] [--prune]
```

**Options:**
- `--dry-run` - Print the changes without making them
- `--yes` - Make the changes without asking. Without it, `policy apply` asks first. Without a terminal, or in CI, it fails naming `--yes`.
- `--prune` - Also delete repository rulesets the file doesn't declare. Without it they're listed and kept.

**What it changes, in this order:**
1. The managed settings that differ, in one update
2. Each declared ruleset that differs, replaced with the declared one
3. Each declared ruleset that's missing, created
4. With `--prune`, each repository ruleset the file doesn't declare, deleted
5. Each variable in `[policy.variables]` that isn't set, created, and each that differs, updated

It stops at the first change GitHub refuses; the changes before it stay made. Declared
rulesets are written before any is deleted, so a ruleset that replaces another is in
force before the old one goes. Variables come last, so a token without
Variables: write still makes every rule change; once the permission is granted, a
second run sets only the variables. It never changes a variable the file doesn't
declare. It lists the rest of what `policy check` reports for an admin to fix by hand:
classic branch protection, and required checks that haven't reported, which clear once
a PR runs them.

**Renaming a ruleset:** rulesets are matched by name, so `policy apply` sees a renamed
ruleset as a new one to create and the old one as undeclared. It creates the new one,
and `--prune` deletes the old one. Until then both apply, so a PR must pass the required
checks of both, or an admin must bypass a ruleset to merge. If you'd rather avoid that,
rename the live ruleset in GitHub's settings before running `policy apply`, which then
updates it in place.

When a ruleset to be created shares a pattern with an undeclared one, the plan warns.
It compares patterns after removing `refs/heads/` or `refs/tags/` and reading
`~DEFAULT_BRANCH` as the default branch's name. Patterns that overlap only as globs,
such as `release/*` and `release/**`, aren't detected; check those yourself.

**apollo-platform-rs:** its `.build-tools/config.toml` excludes `release/*-prep` and
`release/*-rc` from "release branches". It declares "release prep branches", which only
the release app may create but maintainers may push to, and "release RC branches", which
only the release app may write. These replaced a single "release scratch branches" ruleset
on both patterns; run `policy apply --prune` to delete it.

**When it refuses:**
- When any item can't be read, because a change could undo something it didn't see. It
  changes nothing, `--dry-run` included, and names each item with the permission it needs.
- In CI, when `CI` is set or `--ci` is passed, so no CI credential can change the rules.

After making the changes it compares the repository again, and fails if anything it
changed still differs. Running it a second time changes nothing.

**Exit codes:** 0 when the changes were made, when there was nothing to change, and
after `--dry-run`; 1 on an error, an item that can't be read, a refusal, or when you
decline the confirmation.

**Permissions:** what `policy check` needs, plus Administration: write for settings
and rulesets, and Variables: write for variables. Enabling
`delete_branch_on_merge` also needs an organization owner. Run it with an admin's
`gh` login.

---

## Info Commands

### info crates

List all crates in the workspace.

```bash
apollo-build-tools info crates [OPTIONS]
```

**Options:**
- `--json` - Print the crates as one JSON document on stdout

---

### info deps

Show dependency graph.

```bash
apollo-build-tools info deps [CRATE] [OPTIONS]
```

**Arguments:**
- `[CRATE]` - Crate to show dependencies for (optional)

**Options:**
- `--reverse` - Show reverse dependencies (dependents)

---

### info changelog

Extract a version's section from CHANGELOG.md.

```bash
apollo-build-tools info changelog <CRATE> [OPTIONS]
```

**Arguments:**
- `<CRATE>` - Crate to extract changelog for

**Options:**
- `--version <VERSION>` - Version to extract

---

### info select

Ask which crate, and print its name (for shell integration). Without a terminal, or in CI, it fails.

```bash
apollo-build-tools info select
```

---

### info select-path

Ask which crate, and print its path (for shell integration). Without a terminal, or in CI, it fails.

```bash
apollo-build-tools info select-path
```

---

## Justfile Commands

For convenience, common commands are wrapped in the justfile. The release recipes pass
their arguments to the command of the same name, so `just release-start apollo-cache
--version 1.0.0` runs `release start apollo-cache --version 1.0.0`.

| Just Command | Description |
|--------------|-------------|
| `just release-plan <crate>` | Generate release plan |
| `just release-start <crate>` | Start a release |
| `just release-rc [branch]` | Cut the next RC |
| `just release-ship [branch]` | Ship a release once its prep PR has merged |
| `just release-abort [branch]` | Abort a release |
| `just lint-commits` | Validate commit messages |
| `just list-crates` | List workspace crates |
| `just dep-graph` | Show dependency graph |
| `just deps <crate>` | Show crate dependencies |
| `just dependents <crate>` | Show crate dependents |
| `just changeset-list <crate>` | List pending changesets |
| `just changeset-preview <crate>` | Preview changelog |
| `just pr-check` | Validate PR |

## Exit Codes

| Code | Meaning |
|------|---------|
| 0 | Done, including a dry run or a run with nothing to do |
| 1 | Error: invalid arguments, a missing flag in a run that can't ask, a declined confirmation, or a failed Git, GitHub or registry call |
| 2 | Refused by a guard, or drift found by `policy check` |

A command never exits 0 after a failure: a release whose branches can't all be deleted,
or a release branch that doesn't exist, exits 1.

A refusal means the action would be unsafe in the current state. Its message names the
guard and the way forward:

| Guard | Command | Refused when |
|---|---|---|
| `policy_drift` | `release start`, `release ship` | the merge settings don't match what releases need ([preflight](#release-preflight)) |
| `prep_not_merged` | `release ship` | the prep PR is open, or was closed without merging |
| `release_shipped` | `release ci rc-build` | a final tag for the release exists |
| `prep_merged` | `release ci rc-build` | the prep PR has merged |
| `long_lived_branch` | `release abort`, `release ci cleanup` | the branch is under `branches.long_lived_prefix` |
| `unreleased_commits` | `release ci cleanup` | a release branch has commits no tag or the trunk covers |
| `checks_failed` | `release ci land` | a required check failed on the merge-back PR |
| `merge_back_conflicted` | `release ci land` | the merge-back PR conflicts with the trunk |
