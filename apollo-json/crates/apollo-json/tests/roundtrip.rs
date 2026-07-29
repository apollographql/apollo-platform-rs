//! Serialization fidelity: untouched documents round-trip byte-identically,
//! leaves decode lazily, and detach/convert preserve content.

use apollo_json::Document;

fn parse(json: &[u8]) -> Document {
    Document::parse(json.to_vec()).expect("test document parses")
}

/// The byte-identical bar: raw number formats, escape spellings, and key
/// order all survive an untouched round trip.
#[test]
fn untouched_documents_round_trip_byte_identically() {
    let cases: &[&[u8]] = &[
        br#"{"b":1e2,"a":1.50,"big":9007199254740993,"neg":-0.0e-5}"#,
        r#"{"s":"passé","t":"plain","pair":"😀","mix":"a\/b\n"}"#.as_bytes(),
        br#"{"z":1,"a":2,"m":{"y":[],"x":{}}}"#,
        br#"[3.141592653589793238462643383279,1E+2,18446744073709551615]"#,
        b"null",
    ];
    for case in cases {
        assert_eq!(
            parse(case).to_vec(),
            *case,
            "{}",
            String::from_utf8_lossy(case)
        );
    }
}

/// Lazy leaf decoding: numbers parse and strings unescape on access.
#[test]
fn leaves_decode_lazily_on_access() {
    let doc = parse(r#"{"i":-42,"u":18446744073709551615,"f":1.5e2,"s":"passé"}"#.as_bytes());
    let root = doc.root();
    assert_eq!(root.get("i").and_then(|v| v.as_i64()), Some(-42));
    assert_eq!(root.get("i").and_then(|v| v.as_u64()), None);
    assert_eq!(root.get("u").and_then(|v| v.as_u64()), Some(u64::MAX));
    assert_eq!(root.get("u").and_then(|v| v.as_i64()), None);
    assert_eq!(root.get("f").and_then(|v| v.as_f64()), Some(150.0));
    assert_eq!(root.get("f").and_then(|v| v.as_i64()), None);
    assert_eq!(
        root.get("s").and_then(|v| v.as_str()).as_deref(),
        Some("pass\u{e9}")
    );
    assert_eq!(root.get("f").and_then(|v| v.raw_number()), Some("1.5e2"));
}

/// `compact()` produces a byte-identical document in a fresh arena.
#[test]
fn compact_preserves_bytes() {
    let input: &[u8] = r#"{"n":1e2,"s":"passé","deep":{"list":[1,2,{"k":"v"}]}}"#.as_bytes();
    let doc = parse(input);
    assert_eq!(doc.compact().to_vec(), input);
}

/// Legacy conversions preserve content (numbers within `f64`/integer range
/// convert losslessly; formatting is `serde_json`'s).
#[test]
fn legacy_conversions_round_trip_semantically() {
    let input: &[u8] =
        r#"{"a":[1,2.5,true,null],"s":"passé","o":{"n":-7,"u":18446744073709551615}}"#.as_bytes();
    let doc = parse(input);

    let legacy = doc.to_legacy();
    let via_legacy: serde_json::Value =
        serde_json::from_slice(&serde_json::to_vec(&legacy).unwrap()).unwrap();
    let direct: serde_json::Value = serde_json::from_slice(input).unwrap();
    assert_eq!(via_legacy, direct);

    let back = Document::from_legacy(&legacy);
    let reparsed: serde_json::Value = serde_json::from_slice(&back.to_vec()).unwrap();
    assert_eq!(reparsed, direct);
}

/// Conversion keeps key insertion order in both directions.
#[test]
fn legacy_conversions_preserve_key_order() {
    let input: &[u8] = br#"{"z":1,"a":2,"m":3}"#;
    let doc = parse(input);
    let legacy = doc.to_legacy();
    assert_eq!(Document::from_legacy(&legacy).to_vec(), input);
}
