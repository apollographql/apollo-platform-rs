//! Writes the synthetic fixture matrix and merge scenario chunks to disk so
//! they can be consumed outside the benches (differential-corpus packaging,
//! downstream spikes).
//!
//! Usage: `cargo run -p apollo-json-benchmarks --bin generate_fixtures [--release] [OUT_DIR]`
//! (default `target/apollo-json-fixtures`).

use std::fs;
use std::path::PathBuf;

use apollo_json_benchmarks::fixtures::{self, MergeVariant, Size};

fn main() {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/apollo-json-fixtures"));

    let mut files = 0usize;
    let mut bytes = 0usize;

    for fixture in fixtures::matrix() {
        let dir = out.join("matrix").join(fixture.shape.label());
        fs::create_dir_all(&dir).expect("fixture directory must be writable");
        let path = dir.join(format!("{}.json", fixture.size.label()));
        bytes += fixture.json.len();
        fs::write(path, fixture.json).expect("fixture file must be writable");
        files += 1;
    }

    for variant in MergeVariant::ALL {
        for size in Size::ALL {
            let dir = out.join("merge").join(variant.label()).join(size.label());
            fs::create_dir_all(&dir).expect("fixture directory must be writable");
            for (i, chunk) in fixtures::merge_chunks(variant, size)
                .into_iter()
                .enumerate()
            {
                bytes += chunk.len();
                fs::write(dir.join(format!("chunk_{i}.json")), chunk)
                    .expect("fixture file must be writable");
                files += 1;
            }
        }
    }

    println!(
        "wrote {files} files ({:.1} MiB) to {}",
        bytes as f64 / (1024.0 * 1024.0),
        out.display()
    );
}
