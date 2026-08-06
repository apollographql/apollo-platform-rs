//! Builder/sealed vs `make_mut` mutation APIs on the execution-merge
//! workload: merge 8 overlapping subgraph-response chunks into one document
//! and compare the unique-ownership fast path against the degraded case a
//! `make_mut`-only API permits (a clone of the document retained mid-merge).

use apollo_json_benchmarks::fixtures::{MergeVariant, Size, merge_chunks};
use apollo_json_ownership_spike::cow::{Doc, DocBuilder, Node, path_copies, reset_path_copies};
use apollo_json_ownership_spike::median_time;

const ITERS: usize = 21;

fn main() {
    println!("| workload | api | median | path copies / merge |");
    println!("|---|---|---|---|");
    for variant in MergeVariant::ALL {
        for size in [Size::Kb100, Size::Mb1] {
            let chunks: Vec<_> = merge_chunks(variant, size)
                .iter()
                .map(|c| Node::from_json(c.as_str()))
                .collect();
            let label = format!("{}/{}", variant.label(), size.label());

            report(&label, "builder+seal", || {
                let mut builder = DocBuilder::new();
                for chunk in &chunks {
                    builder.merge_chunk(chunk);
                }
                builder.seal()
            });
            report(&label, "make_mut (unique)", || {
                let mut doc = Doc::empty();
                for chunk in &chunks {
                    doc.merge_chunk(chunk);
                }
                doc
            });
            report(&label, "make_mut (clone retained)", || {
                let mut doc = Doc::empty();
                let mut snapshots = Vec::new();
                for chunk in &chunks {
                    // The misuse a make_mut-only API cannot prevent: a live
                    // handle to the in-progress document (deferred telemetry,
                    // a plugin snapshot) forces path copies on every merge.
                    snapshots.push(doc.clone());
                    doc.merge_chunk(chunk);
                }
                drop(snapshots);
                doc
            });
        }
    }
}

fn report(label: &str, api: &str, mut run: impl FnMut() -> Doc) {
    reset_path_copies();
    let mut runs = 0u64;
    let time = median_time(ITERS, || {
        std::hint::black_box(run());
        runs += 1;
    });
    println!(
        "| {label} | {api} | {time:?} | {:.1} |",
        path_copies() as f64 / runs as f64
    );
}
