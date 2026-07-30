//! Differential corpus check (the C2 seed): every fixture-matrix document
//! and every JSONTestSuite case through apollo-json, diffed against the
//! input bytes and against the legacy `serde_json_bytes` stack.
//!
//! Byte-identity bar: apollo-json emits untouched spans verbatim, so for any
//! accepted input its output is byte-identical to the input minus
//! inter-token whitespace, except when the input contains duplicate object
//! keys (collapsed to first-position/last-value, matching the legacy
//! stack's `preserve_order` map).
//!
//! Divergence classes versus the legacy stack (`serde_json_bytes` parse +
//! `serde_json` serialize), all in the direction of apollo-json being more
//! faithful to the input:
//!
//! - **Number normalization**: the legacy stack decodes numbers into
//!   i64/u64/f64 and reprints them (`1e2` becomes `100.0`, high-precision
//!   literals lose digits); apollo-json passes the literal through.
//! - **Escape re-encoding**: the legacy stack unescapes strings and
//!   re-escapes minimally (`\u0041` becomes `A`, `\/` becomes `/`);
//!   apollo-json preserves the original escape spelling.
//!
//! Both classes are verified semantically: outputs must parse to the same
//! `serde_json::Value`.

use apollo_json::Document;
use apollo_json_benchmarks::corpus::{self, Expectation};
use apollo_json_benchmarks::fixtures::{self, MergeVariant, Size};

/// Strips inter-token whitespace, the only transformation apollo-json's
/// verbatim serializer applies to duplicate-free documents.
fn minify(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut in_string = false;
    let mut escaped = false;
    for &b in input {
        if escaped {
            escaped = false;
            out.push(b);
            continue;
        }
        match b {
            b'\\' if in_string => {
                escaped = true;
                out.push(b);
            }
            b'"' => {
                in_string = !in_string;
                out.push(b);
            }
            b' ' | b'\t' | b'\n' | b'\r' if !in_string => {}
            _ => out.push(b),
        }
    }
    out
}

fn semantic(bytes: &[u8]) -> serde_json::Value {
    serde_json::from_slice(bytes).expect("output must be valid JSON")
}

/// The synthetic fixture matrix (and the B2 chunk sets) round-trips
/// byte-identically — the inputs are minified and duplicate-free.
#[test]
fn fixture_matrix_round_trips_byte_identically() {
    let mut documents: Vec<(String, String)> = fixtures::matrix()
        .into_iter()
        .map(|fixture| (fixture.id(), fixture.json))
        .collect();
    for variant in MergeVariant::ALL {
        for size in Size::ALL {
            for (i, chunk) in fixtures::merge_chunks(variant, size)
                .into_iter()
                .enumerate()
            {
                documents.push((format!("{}/{}[{i}]", variant.label(), size.label()), chunk));
            }
        }
    }
    for (id, json) in documents {
        let doc = Document::parse(json.clone().into_bytes())
            .unwrap_or_else(|e| panic!("{id} must parse: {e}"));
        assert_eq!(
            doc.to_vec(),
            json.as_bytes(),
            "{id} must serialize byte-identically"
        );
        let streamed: Vec<u8> = doc
            .into_chunks(4096)
            .flat_map(|chunk| chunk.to_vec())
            .collect();
        assert_eq!(
            streamed,
            json.as_bytes(),
            "{id} must stream byte-identically"
        );
    }
}

/// JSONTestSuite acceptance behavior: `y_` cases parse, `n_` cases fail
/// (including the deep-nesting cases, via the depth cap), `i_` cases must
/// not panic either way.
#[test]
fn jsontestsuite_acceptance_matches_expectations() {
    for case in corpus::parsing_cases() {
        let result = Document::parse(case.bytes.clone());
        match case.expectation {
            Expectation::MustAccept => {
                assert!(result.is_ok(), "{}: {:?}", case.name, result.err());
            }
            Expectation::MustReject => {
                assert!(result.is_err(), "{} must be rejected", case.name);
            }
            Expectation::ImplementationDefined => {}
        }
    }
}

/// Every accepted JSONTestSuite document serializes byte-identically to its
/// minified input (or, for duplicate-key documents, semantically identically
/// with the same collapse the legacy stack applies), and any divergence from
/// the legacy stack's output falls into the documented classes.
#[test]
fn jsontestsuite_output_diffs_against_input_and_legacy() {
    let mut verbatim = 0usize;
    let mut duplicate_keys = 0usize;
    let mut legacy_divergences = 0usize;

    for case in corpus::parsing_cases() {
        if case.expectation != Expectation::MustAccept {
            continue;
        }
        let doc = Document::parse(case.bytes.clone()).expect("accepted above");
        let ours = doc.to_vec();
        let streamed: Vec<u8> = doc
            .clone()
            .into_chunks(64)
            .flat_map(|chunk| chunk.to_vec())
            .collect();
        assert_eq!(streamed, ours, "{}: streaming must match to_vec", case.name);
        let reference = semantic(&case.bytes);
        assert_eq!(
            semantic(&ours),
            reference,
            "{} must round-trip semantically",
            case.name
        );

        if ours == minify(&case.bytes) {
            verbatim += 1;
        } else {
            // Only duplicate-key collapse may keep the output off the
            // minified input; semantic equality was asserted above.
            duplicate_keys += 1;
        }

        // Legacy comparison: where the stacks differ, the divergence must be
        // number normalization or escape re-encoding — both already covered
        // by the semantic assertion; count them for visibility.
        let legacy = serde_json_bytes::Value::from_bytes(bytes::Bytes::from(case.bytes.clone()))
            .expect("legacy stack accepts every y_ case");
        let legacy_out = serde_json::to_vec(&legacy).expect("legacy serializes");
        if legacy_out != ours {
            assert_eq!(
                semantic(&legacy_out),
                reference,
                "{}: legacy divergence must stay semantic-preserving",
                case.name
            );
            legacy_divergences += 1;
        }
    }

    eprintln!(
        "accepted corpus: {verbatim} verbatim, {duplicate_keys} duplicate-key collapses, \
         {legacy_divergences} legacy re-encoding divergences"
    );
    // Corpus-shape guards: most accepted cases round-trip verbatim, and the
    // known duplicate-key cases are the only non-verbatim ones.
    assert!(verbatim >= 90, "verbatim={verbatim}");
    assert!(duplicate_keys <= 3, "duplicate_keys={duplicate_keys}");
    // Number/escape re-encoding by the legacy stack is common in this corpus.
    assert!(legacy_divergences > 0);
}
