//! Differential fuzzing against serde_json: whenever both stacks accept an
//! input they must agree semantically, and apollo-json's output must be a
//! byte-identical round-trip fixpoint.

#![no_main]

use apollo_json::Document;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let ours = Document::parse(data.to_vec());
    let reference: Result<serde_json::Value, _> = serde_json::from_slice(data);
    let (Ok(doc), Ok(reference)) = (ours, reference) else {
        // Acceptance differences are covered by the JSONTestSuite corpus
        // test; here only mutual accepts are compared.
        return;
    };

    let out = doc.to_vec();
    let ours_semantic: serde_json::Value =
        serde_json::from_slice(&out).expect("apollo-json output must be valid JSON");
    assert_eq!(
        ours_semantic, reference,
        "stacks must agree on accepted input"
    );

    let again = Document::parse(out.clone()).expect("own output must reparse");
    assert_eq!(again.to_vec(), out, "round-trip must be byte-identical");
});
