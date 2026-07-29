//! Adversarial inputs: depth and arena caps, malformed documents, and the
//! behavior of deep documents in every iterative path.

use apollo_json::{Document, JsonError, ParseOptions};

fn nested_arrays(depth: usize) -> Vec<u8> {
    let mut json = Vec::with_capacity(depth * 2 + 1);
    json.resize(depth, b'[');
    json.push(b'1');
    json.resize(depth * 2 + 1, b']');
    json
}

#[test]
fn depth_at_the_cap_parses_and_over_it_fails() {
    assert!(Document::parse(nested_arrays(128)).is_ok());
    assert!(matches!(
        Document::parse(nested_arrays(129)),
        Err(JsonError::DepthLimitExceeded { limit: 128 })
    ));

    let options = ParseOptions::default().with_max_depth(16);
    assert!(Document::parse_with_options(nested_arrays(16), &options).is_ok());
    assert!(matches!(
        Document::parse_with_options(nested_arrays(17), &options),
        Err(JsonError::DepthLimitExceeded { limit: 16 })
    ));
}

/// The classic stack-overflow input fails fast with a depth error rather
/// than exhausting the thread stack.
#[test]
fn pathological_nesting_is_rejected_not_overflowed() {
    let mut json = vec![b'['; 100_000];
    json.push(b'1');
    assert!(matches!(
        Document::parse(json),
        Err(JsonError::DepthLimitExceeded { .. })
    ));
}

/// A document at the depth cap flows through every iterative path:
/// serialize, detach, and both legacy conversions.
#[test]
fn deep_document_survives_all_walks() {
    let input = nested_arrays(128);
    let doc = Document::parse(input.clone()).unwrap();
    assert_eq!(doc.to_vec(), input);
    assert_eq!(doc.compact().to_vec(), input);
    let legacy = doc.to_legacy();
    assert_eq!(Document::from_legacy(&legacy).to_vec(), input);
}

#[test]
fn arena_cap_aborts_the_parse() {
    let options = ParseOptions::default().with_max_arena_bytes(1024);
    let big = format!(r#"{{"items":[{}]}}"#, vec!["1"; 2000].join(","));
    assert!(matches!(
        Document::parse_with_options(big.into_bytes(), &options),
        Err(JsonError::ArenaLimitExceeded { .. })
    ));
    // Input alone larger than the cap fails before parsing starts.
    assert!(matches!(
        Document::parse_with_options(vec![b' '; 2048], &options),
        Err(JsonError::ArenaLimitExceeded { .. })
    ));
}

#[test]
fn malformed_documents_are_rejected() {
    let cases: &[&[u8]] = &[
        b"",
        b"  ",
        b"{",
        b"[1,]",
        b"{\"a\":1,}",
        b"{\"a\"}",
        b"{\"a\":}",
        b"[1 2]",
        b"01",
        b"-",
        b"0.",
        b"1e",
        b"1e+",
        b".5",
        b"+1",
        b"tru",
        b"nul",
        b"\"unterminated",
        b"\"tab\tinside\"",
        b"\"bad \\q escape\"",
        b"\"lone \\ud800 surrogate\"",
        b"\"swapped \\ude00\\ud83d\"",
        b"[1]]",
        b"{} {}",
        b"\xef\xbb\xbf{}",
        b"\"\xff\xfe\"",
    ];
    for case in cases {
        assert!(
            matches!(
                Document::parse(case.to_vec()),
                Err(JsonError::Syntax { .. })
            ),
            "expected rejection of {:?}",
            String::from_utf8_lossy(case)
        );
    }
}

#[test]
fn valid_documents_are_accepted() {
    let cases: &[&[u8]] = &[
        b"null",
        b"true",
        b"-0",
        b"1e-005",
        b"\"lonely string\"",
        b" [ 1 , 2 ] ",
        "{\"pair\":\"\u{1F600}\"}".as_bytes(),
        b"[0.5e3, 1E+2, 123456789012345678901234567890]",
    ];
    for case in cases {
        assert!(
            Document::parse(case.to_vec()).is_ok(),
            "expected acceptance of {:?}",
            String::from_utf8_lossy(case)
        );
    }
}

/// Long whitespace and digit runs exercise the word-at-a-time skip loops,
/// including stop positions at every lane of an eight-byte word.
#[test]
fn long_runs_of_whitespace_and_digits_parse() {
    for ws in [1usize, 7, 8, 9, 23, 40] {
        for digits in [1usize, 7, 8, 9, 17, 33] {
            let number = "9".repeat(digits);
            let pad = " \t\n\r ".repeat(ws);
            let json = format!("{pad}[{pad}{number}{pad},{pad}1{pad}]{pad}");
            let doc = Document::parse(json.into_bytes())
                .unwrap_or_else(|e| panic!("ws={ws} digits={digits}: {e}"));
            assert_eq!(doc.to_vec(), format!("[{number},1]").as_bytes());
        }
    }
}

/// Duplicate keys collapse the way `serde_json`'s `preserve_order` map does:
/// first position, first spelling, last value.
#[test]
fn duplicate_keys_keep_first_position_and_last_value() {
    let doc = Document::parse(br#"{"a":1,"b":2,"a":3}"#.to_vec()).unwrap();
    assert_eq!(doc.to_vec(), br#"{"a":3,"b":2}"#);

    // Keys match by logical text, not spelling: `\u0061` is `a`.
    let doc = Document::parse(br#"{"a":1,"\u0061":2}"#.to_vec()).unwrap();
    assert_eq!(doc.to_vec(), br#"{"a":2}"#);
}
