//! Deterministic fixture matrix for the benchmark gate.
//!
//! Sizes (1 KiB to 10 MiB) and shapes are fixed so results stay comparable
//! across runs and across stacks. All fixtures are synthetic: the
//! entity-heavy documents imitate federation `_entities` response shapes and
//! are not captures of production traffic. Generation is seeded per
//! (shape, size) cell, so every run produces byte-identical fixtures.

mod merge;
mod shapes;

pub use merge::{CHUNK_COUNT, MergeVariant, merge_chunks};

use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

/// Total container nesting depth of the deeply-nested shape.
///
/// The requirements doc caps nesting but leaves the number to the crate
/// design; 128 is assumed (serde_json's default recursion limit, which
/// `serde_json_bytes` inherits), and fixtures sit just under it so all three
/// baselines can parse them.
pub const NESTING_DEPTH: usize = 119;

/// Fixture sizes from the benchmark-gate matrix.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Size {
    Kb1,
    Kb10,
    Kb100,
    Mb1,
    Mb10,
}

impl Size {
    pub const ALL: [Size; 5] = [Size::Kb1, Size::Kb10, Size::Kb100, Size::Mb1, Size::Mb10];

    pub fn target_bytes(self) -> usize {
        match self {
            Size::Kb1 => 1024,
            Size::Kb10 => 10 * 1024,
            Size::Kb100 => 100 * 1024,
            Size::Mb1 => 1024 * 1024,
            Size::Mb10 => 10 * 1024 * 1024,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Size::Kb1 => "1KB",
            Size::Kb10 => "10KB",
            Size::Kb100 => "100KB",
            Size::Mb1 => "1MB",
            Size::Mb10 => "10MB",
        }
    }
}

/// Fixture shapes from the benchmark-gate matrix.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Shape {
    /// Many small objects shaped like federation `_entities` responses.
    EntityHeavy,
    /// Long arrays of scalars.
    ListHeavy,
    /// Nesting just under the assumed depth cap (see [`NESTING_DEPTH`]).
    DeeplyNested,
    /// Objects with hundreds of keys (the accepted O(width) COW cost).
    WideObject,
    /// Long strings with no escape sequences.
    StringEscapeFree,
    /// Strings dominated by escape sequences.
    StringEscapeDense,
    /// Int / float / high-precision number mix.
    NumberHeavy,
}

impl Shape {
    pub const ALL: [Shape; 7] = [
        Shape::EntityHeavy,
        Shape::ListHeavy,
        Shape::DeeplyNested,
        Shape::WideObject,
        Shape::StringEscapeFree,
        Shape::StringEscapeDense,
        Shape::NumberHeavy,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Shape::EntityHeavy => "entity_heavy",
            Shape::ListHeavy => "list_heavy",
            Shape::DeeplyNested => "deeply_nested",
            Shape::WideObject => "wide_object",
            Shape::StringEscapeFree => "string_escape_free",
            Shape::StringEscapeDense => "string_escape_dense",
            Shape::NumberHeavy => "number_heavy",
        }
    }
}

/// One cell of the size × shape matrix.
pub struct Fixture {
    pub shape: Shape,
    pub size: Size,
    pub json: String,
}

impl Fixture {
    pub fn id(&self) -> String {
        format!("{}/{}", self.shape.label(), self.size.label())
    }
}

/// Generates the full size × shape matrix.
pub fn matrix() -> Vec<Fixture> {
    Shape::ALL
        .into_iter()
        .flat_map(|shape| {
            Size::ALL.into_iter().map(move |size| Fixture {
                shape,
                size,
                json: generate(shape, size),
            })
        })
        .collect()
}

/// Generates a single fixture document.
pub fn generate(shape: Shape, size: Size) -> String {
    let target = size.target_bytes();
    let mut rng = rng_for(shape.label(), size);
    match shape {
        Shape::EntityHeavy => unit_array(&mut rng, target, "_entities", shapes::entity),
        Shape::ListHeavy => unit_array(&mut rng, target, "items", shapes::list_chunk),
        Shape::DeeplyNested => unit_array(&mut rng, target, "chains", shapes::chain),
        Shape::WideObject => {
            let keys = shapes::wide_row_keys(target);
            unit_array(&mut rng, target, "rows", |rng, out| {
                shapes::wide_row(rng, out, keys);
            })
        }
        Shape::StringEscapeFree => {
            unit_array(&mut rng, target, "strings", shapes::string_escape_free)
        }
        Shape::StringEscapeDense => {
            unit_array(&mut rng, target, "strings", shapes::string_escape_dense)
        }
        Shape::NumberHeavy => unit_array(&mut rng, target, "measurements", shapes::number_batch),
    }
}

/// Deterministic per-cell RNG so fixtures are byte-identical across runs.
pub(crate) fn rng_for(label: &str, size: Size) -> ChaCha8Rng {
    // FNV-1a over the label; stable across Rust releases, unlike
    // `DefaultHasher`.
    let mut seed: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in label.bytes() {
        seed ^= u64::from(byte);
        seed = seed.wrapping_mul(0x0000_0100_0000_01b3);
    }
    ChaCha8Rng::seed_from_u64(seed ^ size.target_bytes() as u64)
}

/// Standard fixture envelope: a `data` object holding one array field filled
/// with `unit`-generated elements until the document reaches `target` bytes.
/// The first element always lands; later ones are skipped if they would
/// overshoot the target by more than 12.5%.
fn unit_array(
    rng: &mut ChaCha8Rng,
    target: usize,
    field: &str,
    mut unit: impl FnMut(&mut ChaCha8Rng, &mut String),
) -> String {
    let mut out = String::with_capacity(target + 8 * 1024);
    out.push_str("{\"data\":{\"");
    out.push_str(field);
    out.push_str("\":[");
    let mut scratch = String::new();
    let mut first = true;
    while out.len() + 3 < target {
        scratch.clear();
        unit(rng, &mut scratch);
        if !first && out.len() + scratch.len() + 4 > target + target / 8 {
            break;
        }
        if !first {
            out.push(',');
        }
        first = false;
        out.push_str(&scratch);
    }
    out.push_str("]}}");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_sizes_are_within_tolerance() {
        for fixture in matrix() {
            let target = fixture.size.target_bytes() as f64;
            let len = fixture.json.len() as f64;
            assert!(
                len >= target * 0.75 && len <= target * 1.3,
                "{}: {} bytes vs {} target",
                fixture.id(),
                fixture.json.len(),
                fixture.size.target_bytes(),
            );
        }
    }

    #[test]
    fn matrix_documents_are_valid_json() {
        for fixture in matrix() {
            serde_json::from_str::<serde_json::Value>(&fixture.json)
                .unwrap_or_else(|e| panic!("{} does not parse: {e}", fixture.id()));
        }
    }

    #[test]
    fn generation_is_deterministic() {
        assert_eq!(
            generate(Shape::EntityHeavy, Size::Kb10),
            generate(Shape::EntityHeavy, Size::Kb10),
        );
    }

    #[test]
    fn deeply_nested_reaches_target_depth() {
        let json = generate(Shape::DeeplyNested, Size::Kb1);
        let mut depth = 0usize;
        let mut max_depth = 0usize;
        let mut in_string = false;
        let mut escaped = false;
        for byte in json.bytes() {
            if escaped {
                escaped = false;
                continue;
            }
            match byte {
                b'\\' if in_string => escaped = true,
                b'"' => in_string = !in_string,
                b'{' | b'[' if !in_string => {
                    depth += 1;
                    max_depth = max_depth.max(depth);
                }
                b'}' | b']' if !in_string => depth -= 1,
                _ => {}
            }
        }
        assert_eq!(max_depth, NESTING_DEPTH);
    }

    #[test]
    fn wide_object_rows_have_hundreds_of_keys() {
        let json = generate(Shape::WideObject, Size::Kb100);
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        let rows = value["data"]["rows"].as_array().unwrap();
        let keys = rows[0].as_object().unwrap().len();
        assert!(keys >= 300, "expected hundreds of keys, got {keys}");
    }
}
