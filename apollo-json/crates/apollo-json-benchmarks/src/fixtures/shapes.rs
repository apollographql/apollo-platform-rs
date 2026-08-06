//! Per-shape document writers.
//!
//! Each unit writer appends one array element; the whole-document writers
//! (deeply nested, wide objects) own their envelope because their structure
//! is not unit-array shaped.

use std::fmt::Write;

use rand::RngExt;
use rand_chacha::ChaCha8Rng;

use super::NESTING_DEPTH;

const WORDS: [&str; 16] = [
    "orbital", "lattice", "quartz", "meridian", "cascade", "ember", "granite", "harbor", "isotope",
    "juniper", "kelvin", "lumen", "monsoon", "nebula", "onyx", "pylon",
];

fn words(rng: &mut ChaCha8Rng, count: usize, out: &mut String) {
    for i in 0..count {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(WORDS[rng.random_range(0..WORDS.len())]);
    }
}

/// One synthetic federation `_entities` element (labelled synthetic: shaped
/// like subgraph traffic, not captured from it).
pub(super) fn entity(rng: &mut ChaCha8Rng, out: &mut String) {
    let id: u32 = rng.random_range(0..1_000_000);
    write!(
        out,
        "{{\"__typename\":\"Product\",\"id\":\"Product:{id:06}\",\"sku\":\"SKU-{:04X}-{:02}\",",
        rng.random_range(0..0xFFFFu32),
        rng.random_range(0..99u32),
    )
    .expect("writing to String cannot fail");
    out.push_str("\"name\":\"");
    words(rng, 3, out);
    out.push_str("\",\"description\":\"");
    let description_words = rng.random_range(4..12);
    words(rng, description_words, out);
    write!(
        out,
        "\",\"price\":{}.{:02},\"quantityAvailable\":{},\"inStock\":{},",
        rng.random_range(1..2000u32),
        rng.random_range(0..100u32),
        rng.random_range(0..5000u32),
        rng.random_bool(0.8),
    )
    .expect("writing to String cannot fail");
    out.push_str("\"tags\":[");
    let tags = rng.random_range(1..4);
    for i in 0..tags {
        if i > 0 {
            out.push(',');
        }
        out.push('"');
        out.push_str(WORDS[rng.random_range(0..WORDS.len())]);
        out.push('"');
    }
    write!(
        out,
        "],\"dimensions\":{{\"weightKg\":{}.{:03},\"heightCm\":{},\"widthCm\":{}}},",
        rng.random_range(0..40u32),
        rng.random_range(0..1000u32),
        rng.random_range(1..300u32),
        rng.random_range(1..300u32),
    )
    .expect("writing to String cannot fail");
    out.push_str("\"reviews\":[");
    let reviews = rng.random_range(0..3);
    for i in 0..reviews {
        if i > 0 {
            out.push(',');
        }
        write!(
            out,
            "{{\"rating\":{},\"body\":\"",
            rng.random_range(1..6u32)
        )
        .expect("writing to String cannot fail");
        let body_words = rng.random_range(2..8);
        words(rng, body_words, out);
        out.push_str("\"}");
    }
    out.push_str("]}");
}

/// One inner array of mixed scalars for the list-heavy shape.
pub(super) fn list_chunk(rng: &mut ChaCha8Rng, out: &mut String) {
    out.push('[');
    let len = rng.random_range(40..120);
    for i in 0..len {
        if i > 0 {
            out.push(',');
        }
        match rng.random_range(0..5u32) {
            0 => write!(out, "{}", rng.random_range(0..1_000_000u32)),
            1 => write!(out, "\"{}\"", WORDS[rng.random_range(0..WORDS.len())]),
            2 => write!(out, "{}", rng.random_bool(0.5)),
            3 => write!(
                out,
                "{}.{:04}",
                rng.random_range(0..1000u32),
                rng.random_range(0..10_000u32)
            ),
            _ => write!(out, "null"),
        }
        .expect("writing to String cannot fail");
    }
    out.push(']');
}

/// One escape-free string element.
pub(super) fn string_escape_free(rng: &mut ChaCha8Rng, out: &mut String) {
    out.push('"');
    let count = rng.random_range(10..30);
    words(rng, count, out);
    out.push('"');
}

/// One escape-dense string element: quotes, backslashes, control characters,
/// `\uXXXX` sequences (including surrogate pairs), and raw multi-byte UTF-8.
pub(super) fn string_escape_dense(rng: &mut ChaCha8Rng, out: &mut String) {
    out.push('"');
    let segments = rng.random_range(20..60);
    for _ in 0..segments {
        out.push_str(WORDS[rng.random_range(0..WORDS.len())]);
        match rng.random_range(0..7u32) {
            0 => out.push_str("\\\""),
            1 => out.push_str("\\\\"),
            2 => out.push_str("\\n"),
            3 => out.push_str("\\t"),
            4 => {
                write!(out, "\\u{:04x}", rng.random_range(1..0x20u32))
                    .expect("writing to String cannot fail");
            }
            // Emoji as a surrogate-pair escape.
            5 => out.push_str("\\ud83d\\ude00"),
            // Raw multi-byte UTF-8.
            _ => out.push_str("héllo中文"),
        }
    }
    out.push('"');
}

/// One array mixing ints, floats, and high-precision / extreme numbers.
pub(super) fn number_batch(rng: &mut ChaCha8Rng, out: &mut String) {
    out.push('[');
    let len = rng.random_range(24..48);
    for i in 0..len {
        if i > 0 {
            out.push(',');
        }
        match rng.random_range(0..8u32) {
            0 => write!(out, "{}", rng.random_range(0..100u32)),
            1 => write!(out, "{}", rng.random::<i64>()),
            2 => write!(out, "{}", u64::MAX - u64::from(rng.random_range(0..100u32))),
            3 => write!(
                out,
                "{}.{:02}",
                rng.random_range(0..10_000u32),
                rng.random_range(0..100u32)
            ),
            // Full f64 precision (17 significant digits).
            4 => write!(out, "0.{:017}", rng.random_range(0..u64::pow(10, 17))),
            // More digits than f64 can represent.
            5 => write!(
                out,
                "3.14159265358979323846264338327950{:03}",
                rng.random_range(0..1000u32)
            ),
            6 => write!(
                out,
                "{}e{}",
                rng.random_range(1..10u32),
                rng.random_range(-300..300i32)
            ),
            _ => write!(out, "-{}", rng.random_range(0..1_000_000u32)),
        }
        .expect("writing to String cannot fail");
    }
    out.push(']');
}

/// One chain nested to [`NESTING_DEPTH`] including the 3 envelope levels
/// (root, `data`, the chains array).
pub(super) fn chain(rng: &mut ChaCha8Rng, out: &mut String) {
    const ENVELOPE_DEPTH: usize = 3;
    let pairs = (NESTING_DEPTH - ENVELOPE_DEPTH) / 2;
    for _ in 0..pairs {
        out.push_str("{\"n\":[");
    }
    write!(out, "{}", rng.random_range(0..1_000_000u32)).expect("writing to String cannot fail");
    for _ in 0..pairs {
        out.push_str("]}");
    }
}

/// Key count for [`wide_row`]: hundreds of keys wherever the size budget
/// allows. Below ~2 KiB the width is reduced so the document still fits.
pub(super) fn wide_row_keys(target: usize) -> usize {
    (target / 26).clamp(32, 400)
}

/// One object with `keys` scalar-valued keys.
pub(super) fn wide_row(rng: &mut ChaCha8Rng, out: &mut String, keys: usize) {
    out.push('{');
    for i in 0..keys {
        if i > 0 {
            out.push(',');
        }
        write!(out, "\"f{i:03}\":").expect("writing to String cannot fail");
        match rng.random_range(0..5u32) {
            0 => write!(out, "{}", rng.random_range(0..1_000_000u32)),
            1 => write!(out, "\"{}\"", WORDS[rng.random_range(0..WORDS.len())]),
            2 => write!(out, "{}", rng.random_bool(0.5)),
            3 => write!(
                out,
                "{}.{:02}",
                rng.random_range(0..1000u32),
                rng.random_range(0..100u32)
            ),
            _ => write!(out, "null"),
        }
        .expect("writing to String cannot fail");
    }
    out.push('}');
}
