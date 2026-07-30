//! Raw-byte parser fuzzing: arbitrary input under varied depth and arena
//! caps must never panic; accepted documents must serialize, and the
//! serialized bytes must reparse to a byte-identical fixpoint.

#![no_main]

use apollo_json::{Document, ParseOptions};
use libfuzzer_sys::fuzz_target;

const DEPTHS: [usize; 4] = [1, 8, 128, 4096];
const CAPS: [usize; 4] = [256, 64 << 10, 1 << 20, u32::MAX as usize];

fuzz_target!(|data: &[u8]| {
    let Some((&selector, json)) = data.split_first() else {
        return;
    };
    let options = ParseOptions::default()
        .with_max_depth(DEPTHS[(selector & 0x03) as usize])
        .with_max_arena_bytes(CAPS[((selector >> 2) & 0x03) as usize]);

    let Ok(doc) = Document::parse_with_options(json.to_vec(), &options) else {
        return;
    };

    let out = doc.to_vec();
    let streamed: Vec<u8> = doc
        .clone()
        .into_chunks(1 + (selector as usize) * 7)
        .flat_map(|chunk| chunk.to_vec())
        .collect();
    assert_eq!(streamed, out, "streaming must agree with to_vec");
    assert_eq!(doc.compact().to_vec(), out, "compaction must preserve bytes");

    // The serializer's output is a fixpoint: it reparses (under the same
    // caps — output is never deeper or larger than the accepted input) and
    // reserializes byte-identically.
    let again = Document::parse_with_options(out.clone(), &options)
        .expect("serializer output must reparse");
    assert_eq!(again.to_vec(), out, "reparse must be byte-identical");
});
