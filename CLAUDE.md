# Apollo Platform Rust Libraries

Shared libraries for internal Apollo projects. **These guidelines are mandatory and must be followed without exception.**

## Code Quality

These standards are non-negotiable. Code that violates them will be rejected in review.

- Write idiomatic Rust. Clippy warnings and errors are FATAL - fix them immediately.
- Self-review all changes before submitting. Ensure code is well-factored and idiomatic.
- One purpose per file. If a module grows large, refactor into submodules.
- No dead code. Remove it, don't comment it out.
- Minimal public API: prefer `private` → `pub(crate)` → `pub`. Only expose what must be public.

## Process

Always follow these practices. When in doubt, ask rather than assume.

- Ask clarifying questions when requirements are unclear. Do not guess or make assumptions.
- Never implement workarounds to make tests pass. If tests fail, understand why.
- No backwards-compatibility hacks without explicit approval. One correct code path, not multiple paths.
- Tests must add value, not just coverage. Keep the codebase small and digestible.

## Technical Requirements

- Rust 2024 edition only. Rust 2021 is not supported.
- Always check latest dependency versions before adding. Do not rely on cached knowledge.

## Planning and Task Management

- For complex tasks with multiple valid approaches or architectural decisions, use **EnterPlanMode** to explore
  and design before implementing. Present the plan for approval before writing code.
- For straightforward multi-step tasks, use **TodoWrite** to track progress and ensure no steps are missed.
- When planning, focus on WHAT needs to be done, not time estimates. Break work into logical commits.
- Always split up changes into small, self-contained commits. These don't always need to have full test and doc updates, 
  instead focus on communicating intent.
- If a plan exceeds ~5 commits, suggest splitting into multiple PRs.
- Update todo status in real-time: mark tasks in_progress when starting, completed immediately when done.
- If blocked or uncertain during implementation, ask questions rather than deviating from the plan.
- Documentation updates should always be separate commits.