We are writing a set of shared libraries that will be used by internal projects at Apollo it is ESSENTIAL that:

- When writing code it MUST be idiomatic Rust. Clippy will be used and WARNINGs or ERRORs will be treated as FATAL.
- When you make changes self review your code to ensure that the code that you have written is well factored.
- If a module is getting large then refactor it into multiple submodules. Each file should in general have one purpose.
- Non-idiomatic or badly factored Rust WILL be caught in review and the code will be rejected. DO NOT LET THIS HAPPEN.
- When writing or refactoring code DO NOT fall back to behavior to make tests pass, ask me clarifying questions.
- When checking linting DO NOT leave dead code in the codebase, remove it.
- If you are thinking about introducing backward-compatibility then ASK if this is appropriate. The default is that
  there should be one code path and that path should be the correct one, NOT multiple paths for backwards compatibility.
- When adding dependencies ALWAYS check the latest version and use that, do not rely on your past knowledge of what the
  latest version is.
- When you are unsure then ask me questions, don't go ahead and implement solutions until there is a clear understanding
  of what we are trying to achieve.
- When adding tests make sure that they are actually ADDING VALUE. Do not test for the sake of testing. Keep the
  codebase small and testable and digestible.
- Rust modules/structs should be private by default, then pub(crate), then pub, the goal is to minimize the public API
  unless it is clear that they are supposed to be part of the public API.