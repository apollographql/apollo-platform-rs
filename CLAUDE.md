# Apollo Platform Rust Libraries

Shared libraries for internal Apollo projects. **These guidelines are mandatory and must be followed without exception.**

See [DEVELOPMENT.md](./DEVELOPMENT.md) for the contributor workflow: commit format, PR structure, and changeset authoring.

## Code Quality

These standards are non-negotiable. Code that violates them will be rejected in review.

- Write idiomatic Rust. Clippy warnings and errors are FATAL - fix them immediately.
- Self-review all changes before submitting. Ensure code is well-factored and idiomatic.
- One purpose per file. If a module grows large, refactor into submodules.
- No dead code. Remove it, don't comment it out.
- Minimal public API: prefer `private` → `pub(crate)` → `pub`. Only expose what must be public.
- For groundwork with no caller yet, use `pub(crate)` + `#[allow(dead_code)]` rather than promoting to `pub` ahead of time. The change that wires up the public surface is responsible for removing the annotation and bumping visibility.
- No internal references in source. Jira keys (e.g. `RR-XXX`), epic names, design-doc names, and PR numbers are opaque to anyone reading later and rot as projects move. Inline the rationale in plain English, or link to a public spec or RFC. Applies to code, comments, docstrings, commit messages, and PR descriptions.

## Core Libraries

This repository provides shared libraries that are the **required choice** for the problem areas they cover.
Before introducing new types, traits, or helpers in any of these areas, check whether the corresponding core
library already solves the problem. Rolling a parallel mechanism is a review-blocking defect — even if it looks
simpler in isolation, it fragments the platform and erodes the value of the shared library.

The list below highlights the most commonly missed libraries; it **is not exhaustive**. Other crates in this
repo (under the `apollo-*` directories at the workspace root) cover further shared concerns — always scan the
workspace for an existing crate before inventing a new abstraction, regardless of whether the area appears
here.

- **`apollo-configuration`** — typed configuration loading. Use the `#[configuration]` attribute for YAML
  parsing with friendly error reporting, JSON Schema generation, validation, field defaults, and environment
  variable expansion. **Reach for it whenever** a crate needs to read user-supplied config.

  **Parsing YAML — always go through apollo-configuration.** Do not hand-roll `serde_yaml::from_str` or
  similar; `apollo_configuration::parse_yaml` is the only supported entry point for parsing and gives you
  validation, defaults, and the `${...}` expansion that users hit in real configs. Use
  `ParseYamlOptions::parse_with_provenance` instead when the caller also needs the list of paths
  `ParseYamlOptions::inject` overrode.

  **Layering an env-var or CLI-flag override onto a config path — use `ParseYamlOptions::inject`.**
  It writes a value at a path before parsing, as if the document had set it there, and records
  where the value came from so a later validation error names that source. Do not hand-roll a
  post-parse override or a second pass over the deserialized struct.

  **Test fixtures — `indoc!` + variable substitution, never `format!`.** Building YAML by `format!`'ing
  string fragments together produces fragile, hard-to-read fixtures and bypasses the expansion path users
  actually use. Instead:

  - Write the YAML as a single `indoc!` block so indentation and structure are visible.
  - Use `${env.VAR_NAME}` placeholders for dynamic values and substitute them via a `ParseYamlOptions` with
    `MapVariables`. Crates typically expose a `parse_config_with_vars(yaml, &[(name, value), ...])` helper in
    `tests/common/mod.rs` — use it (and add it if it isn't there yet). The substitution path is exactly the
    one users exercise via `${env.…}` in their configs.

  For inline PEM, encoded credentials, or other multi-line literals, declare them as separate `let` bindings
  above the YAML and reference them through `${env.…}` rather than templating them in via `format!`. See
  `apollo-http-client/tests/proxy.rs` for the canonical pattern.
- **`apollo-redaction`** — sensitive-data handling. Wrap secrets in `Redacted<T, Strategy>` so they redact on
  `Display`, `Debug`, and serde output; strategies cover passwords, URL hosts/passwords, IPs, emails, and
  custom prefixes/suffixes. **Reach for it whenever** a value (credentials, tokens, PII, connection strings)
  must not leak through logs, error messages, or accidental serialization.
- **`apollo-errors`** — structured error definitions. Define error enums with `#[derive(Error)]` to get
  multi-format rendering (JSON, GraphQL, HTML, plain text), HTTP status mapping, tower-http integration, and
  diagnostic codes via miette. **Reach for it whenever** a crate defines its own error type — do not hand-roll
  `thiserror`-only errors for code paths that may surface to users or HTTP responses.

When in doubt, search the relevant crate's `src/lib.rs` docs and `README.md` before proposing a new abstraction.
If a core library is *almost* a fit but missing a capability, extend the core library — do not work around it.

## Tests

- Tests must add value, not just coverage. Keep the codebase small and digestible.
- Avoid duplicating test logic. Extract shared setup into test utilities in a `common` or `fixtures` module.
- Excessive mocking is a code smell. Prefer integration-style tests with real dependencies where practical.
- Structure tests clearly: arrange, act, assert. Name tests to describe the behavior being verified.

## Comments and Documentation

### Document what was done, not what was avoided

Phrases that announce the absence of a problem nobody raised — "No X required",
"No additional Y", "No impact on Z" — introduce doubt where there wasn't any.
They draw attention to a non-issue and signal defensiveness. Apply to commit
messages, changesets, PR descriptions, rustdoc, and code comments.

**Reject:**

- *"No user-facing behaviour changes for callers using X."* — if the change is
  to Y, X being unaffected is implicit.
- *"No new dependencies."* — if a dependency was added, name it; otherwise don't.
- *"No backwards-compatibility issues."* — the breaking-change marker (or its
  absence) already conveys this.
- *"No additional configuration needed."* — describe what was added; the existing
  config surface is implicitly unchanged.

**Acceptable** when omitting the statement would leave a *reasonable* reader
genuinely wondering — e.g. "No migration required" for a change that resembles
ones that historically required migration. When in doubt, omit.

### Code Comments

- No useless comments explaining what changed or why something was removed. Comments must be useful for the
  current state of the code.
- Add comments only where code is not self-explanatory. Focus on explaining "why" and high-level "how", not
  restating what the code does.
- Fix typos immediately.

### Rust Docs

Every rustdoc answers one question: **"how do I use this?"** Not "how does this work inside?", not "why was it
designed this way?", not "what alternatives were considered?". You just wrote the implementation, so the
implementation is top-of-mind — resist the temptation to document it.

**Rules:**

- Keep docs concise. Cut sentences that do not help a user call the API.
- Do NOT list internal files, modules, function names, or struct names. The user reads the public API surface,
  not the source tree.
- Do NOT describe architecture, lifecycle, or implementation details (spawning, drop guards, derived tokens,
  channels, request flow). Describe what the user calls, what comes back, and when errors fire.
- Do NOT reference internal artifacts: Jira keys, epic names, design docs, PR numbers, or sprint names. They
  are opaque to external readers and rot as the project evolves. If the rationale matters, inline it in plain
  English. If a public spec or RFC explains it, link to that.
- No duplication between module-level and item-level docs, or between type-level and variant/field-level docs.
  Keep the explanation on the most specific item.
- Include examples only where they clarify canonical usage. Examples must compile (`cargo test --doc` will
  catch breakage) and show the canonical usage rather than every variation.
- Use rustdoc-standard section headers: `# Example`, `# Errors`, `# Panics`, `# Safety`. Avoid editorialized
  headers like "# Common case" or "# Quick start" except at crate level.

**Pre-flight checklist** — before finalizing any docstring:

- [ ] Could a user with no knowledge of the implementation call this from the doc alone?
- [ ] Have all sentences describing internals (spawning, guards, derived tokens, request lifecycle) been deleted?
- [ ] Are there any references to internal types you do not expose, or internal artifacts (tickets, epics, PRs)?
- [ ] Is any prose duplicated between module/item or type/variant levels?
- [ ] Do examples compile and show the canonical usage?

**Anti-patterns to refuse:**

- *Lifecycle walkthroughs* — "Each call dispatches via `spawn_blocking`, the future holds a guard, the task
  continues until it observes…". Replace with: what the user calls, what comes back, when errors fire.
- *Documented response futures* — a `type Future` whose only public surface is `.await` gets no docstring or a
  one-liner. Internal mechanics belong nowhere.
- *"The common case is X, but you can also Y" prose* — demonstrate canonical usage and stop; let the API
  surface speak for the alternatives.
- *Module-level prose that duplicates item-level docs* — module docs orient (one-line overview, link to a
  guide). Item docs instruct.
- *Architectural overviews of the codebase* ("mod foo holds X, mod bar holds Y") — that is an internal
  architecture note, not user documentation.
- *Pre-empting non-existent concerns* — "No X required", "No impact on Y", and similar reassurances about
  issues nobody raised. See "Document what was done, not what was avoided" above.

**Good vs reject — same type, two doc styles:**

```rust
// GOOD: enables the reader to use the type.
/// Tower [`Service`] adapter that runs a [`BlockingService`] on the tokio blocking thread pool.
///
/// Prefer [`ServiceBuilderExt::blocking_service`] for normal use.
///
/// # Cancellation
/// Drop the future to cancel the in-flight task; the closure must check its
/// [`CancellationToken`] cooperatively.
```

```rust
// REJECT: educates the reader about the implementation.
/// Tower [`Service`] adapter that runs a [`BlockingService`] on the tokio blocking thread pool.
///
/// Each call dispatches the work via [`tokio::task::spawn_blocking`] and yields a future that
/// resolves when the blocking task completes. A child [`CancellationToken`] is derived per call
/// — from the parent token supplied at construction if any, otherwise standalone — and the
/// adapter future holds a [`DropGuard`] on it. Dropping the future before it resolves cancels
/// the child token immediately, so timeouts, client disconnects, and other upstream
/// cancellations propagate cooperatively into the blocking thread without ghost threads.
```

### Book Documentation

- Keep information current and accurate.
- Focus on user-facing concepts. Avoid low-level implementation details unless directly relevant to usage.

## Pull Requests

The repository template at `.github/PULL_REQUEST_TEMPLATE.md` is intentionally minimal: a guidance comment
plus the two CI-load-bearing checkboxes. CI parses the checkboxes to decide whether a missing changeset or a
`cargo-semver-checks` finding is a real failure or a flagged false positive — removing them breaks that
detection.

- **The body is the author's words, not a diff summary.** If an agent is drafting, ask it to use your
  framing verbatim. Add prose only when the title and diff don't speak for themselves — the *why*,
  breaking-change details, security-relevant surface, or a non-obvious reading order. Otherwise leave
  the body empty.
- **Structure is optional.** Plain paragraphs are fine. For larger PRs the conventional headings
  `## Change`, `## Impact`, and `## Review Strategy` may be used, but never include an empty heading or
  leftover HTML-comment prompts.
- **Title is a single conventional commit line**, including `!` for breaking changes
  (e.g., `feat(apollo-cache)!: rename Builder::with_ttl`).
- **The two checkboxes are CI-load-bearing.** Do not silently leave them unticked when they apply, and do
  not tick them by default:
  - `[ ] No changeset required (CI, docs, or internal tooling only)` — tick **only** when the PR does not
    touch any library crate's user-visible surface. CI will otherwise fail when no `changesets/*.md` file is
    present.
  - `[ ] Not a breaking change (cargo-semver-checks false positive)` — tick **only** when
    `cargo-semver-checks` reports a finding that is genuinely a false positive (e.g., an item moved but
    re-exported at the same path). When ticking it, explain in the body why the finding is a false positive
    so the reviewer can verify.
- **Open the PR with `gh pr create`** so the template comment is preserved and the checkboxes appear in the
  body. Do not pass `--body` with a free-form string that drops the checkboxes.
- **No Jira keys in the body.** The Jira ↔ GitHub connector handles linkage via the branch name; embedding
  `RR-XXX` (or commented-out `<!-- [RR-XXX] -->`) is noise for anyone reading later.

See [DEVELOPMENT.md](./DEVELOPMENT.md) → "Pull Requests" for body guidance, worked examples, and the full
list of defensive-negative phrases to avoid.

## Process

Always follow these practices. When in doubt, ask rather than assume.

- Ask clarifying questions when requirements are unclear. Do not guess or make assumptions.
- Never implement workarounds to make tests pass. If tests fail, understand why.
- No backwards-compatibility hacks without explicit approval. One correct code path, not multiple paths.

## Technical Requirements

- Rust 2024 edition only. Rust 2021 is not supported.
- Always check latest dependency versions before adding. Do not rely on cached knowledge.

## Planning and Task Management

- For complex tasks with multiple valid approaches or architectural decisions, use **EnterPlanMode** to explore
  and design before implementing. Present the plan for approval before writing code.
- For straightforward multi-step tasks, use **TodoWrite** to track progress and ensure no steps are missed.
- When planning, focus on WHAT needs to be done, not time estimates. Break work into logical commits.
- Always split up changes into small, self-contained commits. Each commit should be easy to review independently.
- Keep refactorings in separate commits (or separate PRs if substantial).
- If a plan exceeds ~5 commits, suggest splitting into multiple PRs.
- Update todo status in real-time: mark tasks in_progress when starting, completed immediately when done.
- If blocked or uncertain during implementation, ask questions rather than deviating from the plan.
- Documentation updates should always be separate commits.