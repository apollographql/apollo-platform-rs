#![cfg(target_os = "macos")]
//! Macro expansion tests using macrotest
//!
//! These tests verify that the derive macro generates the expected code.
//! Test cases are in tests/expand/*.rs and their expected output is in tests/expand/*.expanded.rs
//!
//! To update the expected expansion output, run:
//! ```sh
//! MACROTEST=overwrite cargo test --test macrotest
//! ```
//! Note: that linkme produces different output on different platforms, so we only test on OSX as
//! this is what we develop on.

#[test]
fn expand() {
    macrotest::expand("tests/expand/*.rs");
}
