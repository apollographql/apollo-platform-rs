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

## Tests

- Tests must add value, not just coverage. Keep the codebase small and digestible.
- Avoid duplicating test logic. Extract shared setup into test utilities in a `common` or `fixtures` module.
- Excessive mocking is a code smell. Prefer integration-style tests with real dependencies where practical.
- Structure tests clearly: arrange, act, assert. Name tests to describe the behavior being verified.

## Comments and Documentation

### Code Comments

- No useless comments explaining what changed or why something was removed. Comments must be useful for the
  current state of the code.
- Add comments only where code is not self-explanatory. Focus on explaining "why" and high-level "how", not
  restating what the code does.
- Fix typos immediately.

### Rust Docs

Rust documentation must be **user-focused**, enabling users to use the library effectively.

- Keep docs concise. Avoid verbose explanations.
- Do NOT list internal files, functions, or struct names. Users don't need to know the internal structure.
- Do NOT expose architectural or implementation details. Focus on what the user can do, not how it works internally.
- Include examples where they help clarify usage. Ensure examples compile and are correct.

### Book Documentation

- Keep information current and accurate.
- Focus on user-facing concepts. Avoid low-level implementation details unless directly relevant to usage.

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