---
type: refactor!
description: require users to derive miette::Diagnostic separately
---

Users must now derive `miette::Diagnostic` alongside `apollo_errors::Error` instead of having the diagnostic implementation generated automatically. This gives users full control over miette's diagnostic attributes (`#[diagnostic(code(...), help(...), url(...), severity(...))]`) which are now processed directly by miette's derive macro.

Migration: Add `#[derive(Diagnostic)]` and `use miette::Diagnostic` to all error types. For transparent enum variants, change `#[error(transparent)]` to `#[diagnostic(transparent)]`.