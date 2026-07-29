//! Differential-testing corpus, shared between the benchmark gate and the
//! correctness gate's byte-identical serialization check.
//!
//! The corpus has two halves:
//!
//! - the vendored JSONTestSuite cases exposed by this module, and
//! - the synthetic fixture matrix from [`crate::fixtures`] (write it to disk
//!   with the `generate-fixtures` binary).

use std::fs;
use std::path::PathBuf;

/// Expected parse outcome of a corpus case, per the JSONTestSuite filename
/// convention.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Expectation {
    /// `y_` prefix: a conforming parser must accept.
    MustAccept,
    /// `n_` prefix: a conforming parser must reject.
    MustReject,
    /// `i_` prefix: implementation-defined.
    ImplementationDefined,
}

/// One corpus document. `bytes` is raw file content — many cases are
/// intentionally not valid UTF-8.
pub struct Case {
    pub name: String,
    pub expectation: Expectation,
    pub bytes: Vec<u8>,
}

/// Root of the vendored JSONTestSuite checkout.
pub fn jsontestsuite_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("corpus")
        .join("JSONTestSuite")
}

/// All `test_parsing` cases, sorted by name.
pub fn parsing_cases() -> Vec<Case> {
    let dir = jsontestsuite_dir().join("test_parsing");
    let mut cases: Vec<Case> = fs::read_dir(&dir)
        .expect("vendored corpus must be present")
        .map(|entry| {
            let entry = entry.expect("corpus directory must be readable");
            let name = entry.file_name().into_string().expect("ASCII filenames");
            let expectation = match name.as_bytes()[0] {
                b'y' => Expectation::MustAccept,
                b'n' => Expectation::MustReject,
                b'i' => Expectation::ImplementationDefined,
                other => panic!("unexpected corpus filename prefix {other:?} in {name}"),
            };
            Case {
                bytes: fs::read(entry.path()).expect("corpus file must be readable"),
                name,
                expectation,
            }
        })
        .collect();
    cases.sort_by(|a, b| a.name.cmp(&b.name));
    cases
}

/// All `test_transform` cases as (name, bytes), sorted by name.
pub fn transform_cases() -> Vec<(String, Vec<u8>)> {
    let dir = jsontestsuite_dir().join("test_transform");
    let mut cases: Vec<(String, Vec<u8>)> = fs::read_dir(&dir)
        .expect("vendored corpus must be present")
        .map(|entry| {
            let entry = entry.expect("corpus directory must be readable");
            let name = entry.file_name().into_string().expect("ASCII filenames");
            (
                name,
                fs::read(entry.path()).expect("corpus file must be readable"),
            )
        })
        .collect();
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Guards against a partial or modified vendoring; counts match upstream
    /// commit 1ef36fa01286573e846ac449e8683f8833c5b26a.
    #[test]
    fn vendored_corpus_is_complete() {
        let cases = parsing_cases();
        assert_eq!(cases.len(), 318);
        let count = |e: Expectation| cases.iter().filter(|c| c.expectation == e).count();
        assert_eq!(count(Expectation::MustAccept), 95);
        assert_eq!(count(Expectation::MustReject), 188);
        assert_eq!(count(Expectation::ImplementationDefined), 35);
        assert_eq!(transform_cases().len(), 22);
    }

    /// The `y_` half of the corpus must be parseable by the legacy stack the
    /// differential check (C2) diffs against.
    #[test]
    fn legacy_stack_accepts_all_must_accept_cases() {
        for case in parsing_cases() {
            if case.expectation == Expectation::MustAccept {
                serde_json_bytes::Value::from_bytes(bytes::Bytes::from(case.bytes))
                    .unwrap_or_else(|e| panic!("{}: {e}", case.name));
            }
        }
    }
}
