//! This file is a low-but-best-effort test that apollo-errors-derive doesn't output code that
//! requires users to add a bunch of dependencies that they don't actually use themselves.
//!
//! It's not perfect since there could theoretically be a dependency of the apollo-errors-derive
//! itself that *is* available here, but at the time of writing, there is no overlap between macro
//! dependencies and runtime dependencies.

#![allow(unused)] // everything is unused, we just need it to compile.

use apollo_errors::miette;

#[derive(Debug, apollo_errors_derive::Error, miette::Diagnostic)]
enum Error {
    #[error("just checking")]
    #[diagnostic(code(errors::example))]
    Example,
}
