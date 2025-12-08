Self-review the changes in this branch compared to main. Here is your plan that you must follow, use the **TodoWrite** tool to track progress:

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

Check the comments for:
1. Typos.
2. Useless comments that relate to the change being reviewed, e.g. Removed fn foo because it is now in module bar. Comments must be useful for the current state of the code, to explaining where it came from.
3. Missing code comments where the code is not self-explanatory. These will be typically within a function and will explain how things work at a high level to help developers understand the code.

Check the rust docs for:
1. Documentation that is too verbose
2. Lists files or functions or structs.
3. Architectural internal details.
4. Missing or incorrect examples.

Rust documentation must be user-focused, enabling them to use the library, not understand the architecture.

Check the book docs for:
1. Outdated or incorrect information.
2. Low-level details that are not relevant to the user.

Give me a report of what needs to be improved.  


