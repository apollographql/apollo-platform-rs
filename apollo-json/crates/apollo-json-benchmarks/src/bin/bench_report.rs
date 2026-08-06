//! Renders Criterion's saved estimates as the markdown table checked into
//! `RESULTS.md`.
//!
//! Usage: `cargo run -p apollo-json-benchmarks --bin bench_report [CRITERION_DIR]`
//! (default `target/criterion`), after a `cargo bench -p apollo-json-benchmarks`.

use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let root = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/criterion"));
    let mut rows = Vec::new();
    collect(&root, &mut rows);
    if rows.is_empty() {
        eprintln!(
            "no Criterion results under {} — run `cargo bench -p apollo-json-benchmarks` first",
            root.display()
        );
        std::process::exit(1);
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    println!("| Benchmark | Median | Throughput |");
    println!("|---|---|---|");
    for (id, median_ns, throughput) in rows {
        println!("| {id} | {} | {} |", format_time(median_ns), throughput);
    }
}

/// Recursively collects `(full_id, median_ns, throughput)` from every
/// `new/benchmark.json` + `new/estimates.json` pair under `dir`.
fn collect(dir: &Path, rows: &mut Vec<(String, f64, String)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if path.file_name().is_some_and(|name| name == "new") {
            if let Some(row) = read_result(&path) {
                rows.push(row);
            }
        } else {
            collect(&path, rows);
        }
    }
}

fn read_result(new_dir: &Path) -> Option<(String, f64, String)> {
    let benchmark: serde_json::Value =
        serde_json::from_slice(&fs::read(new_dir.join("benchmark.json")).ok()?).ok()?;
    let estimates: serde_json::Value =
        serde_json::from_slice(&fs::read(new_dir.join("estimates.json")).ok()?).ok()?;
    let id = benchmark["full_id"].as_str()?.to_owned();
    let median_ns = estimates["median"]["point_estimate"].as_f64()?;
    let throughput = match benchmark["throughput"]["Bytes"].as_f64() {
        Some(bytes) => {
            let mib_per_s = bytes / (median_ns / 1e9) / (1024.0 * 1024.0);
            format!("{mib_per_s:.0} MiB/s")
        }
        None => "-".to_owned(),
    };
    Some((id, median_ns, throughput))
}

fn format_time(ns: f64) -> String {
    if ns >= 1e9 {
        format!("{:.2} s", ns / 1e9)
    } else if ns >= 1e6 {
        format!("{:.2} ms", ns / 1e6)
    } else if ns >= 1e3 {
        format!("{:.2} µs", ns / 1e3)
    } else {
        format!("{ns:.0} ns")
    }
}
