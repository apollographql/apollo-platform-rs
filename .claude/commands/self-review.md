Self-review the changes in this branch compared to main.

**FIRST**, before doing anything else, create a todo list using **TodoWrite** with ONE item for each review category below:
1. Git history review (commit size, refactoring separation)
2. Code quality review (idiomatic rust, factoring, modules)
3. Test review (value, duplication, coverage, structure)
4. Security review
5. API surface review (visibility, semver)
6. Comments review (typos, usefulness)
7. Rust docs review (user-focused, examples)
8. Book docs review (if applicable)
9. Changeset review (if applicable)
10. Stale references check (for any removals)
11. Test placement review (after refactoring)
12. Code placement review (cfg(test) helpers)

Work through each todo item one at a time, marking it in_progress when you start and completed when done. Here are the details for each category:

Check the git history for:
1. Commits that are too large to review and that should be broken up into smaller commits.
2. Refactorings that should be moved into a separate PR.

Check the code for:
1. Non-idiomatic rust
2. Badly factored code and large files that should be split into separate modules.
3. Tests that do not add value, tests that are duplicated, badly structured tests that need refactoring, missing test utilities.
4. Missing test coverage, be careful to only suggest tests that add value, tests that use excessive mocking are a smell.
5. Security vulnerabilities.
6. Spec compliance issues.

Check the API surface for:
1. Public types that expose internal structure unnecessarily. Consider using a private inner type with a public wrapper struct to avoid semver-breaking changes when internals change.
2. Public constructors or methods that users shouldn't call directly - these should be `pub(crate)` or private.
3. Semver implications of public type changes.

Check the comments for:
1. Typos.
2. Useless comments that relate to the change being reviewed, e.g. Removed fn foo because it is now in module bar. Comments must be useful for the current state of the code, to explaining where it came from.
3. Missing code comments where the code is not self-explanatory. These will be typically within a function and will explain how things work at a high level to help developers understand the code.

Check the rust docs for:
1. Documentation that is too verbose
2. Lists files or functions or structs.
3. Architectural internal details or implementation stages - these do NOT belong in `//!` module docs. Users don't care how the code works internally.
4. Missing or incorrect examples.

Rust documentation must be user-focused, enabling them to use the library, not understand the architecture.

Check the book docs for:
1. Outdated or incorrect information.
2. Low-level details that are not relevant to the user.

Check changesets for:
1. Focus on USER impact, not internal improvements. Describe what users need to do differently.
2. Bad: "Refactored X into Y for better maintainability"
3. Good: "The X API has changed. Update your code from `foo()` to `bar()`"

Check for stale references after removals:
1. If any feature, type, or concept was removed, run `rg "<removed-term>"` across the entire repo.
2. Check book, README, and other docs for leftover mentions of removed features.
3. Check architecture documentation lists for removed files/types.

Check tests after refactoring:
1. Tests that were modified - do they now duplicate other tests? Delete redundant tests instead of repurposing them.
2. Tests for removed features should be deleted, not modified to test something else.
3. Test comments that repeat the expect message or test name should be removed.

Check code placement:
1. `#[cfg(test)]` helpers that are `pub(crate)` but only used in one module should be moved into that module and made private.

Give me a report of what needs to be improved.
