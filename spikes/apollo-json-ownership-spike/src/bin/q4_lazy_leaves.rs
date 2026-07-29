//! Eager vs lazy leaf handling, measured on sonic-rs: default parse (numbers
//! eagerly converted, output reformatted) vs `use_rawnumber()` (numbers kept
//! as input spans, emitted verbatim), on the pass-through workload and on
//! sparse access at increasing access rates to find the crossover.

use apollo_json_benchmarks::fixtures::{Shape, Size, generate};
use apollo_json_ownership_spike::median_time;
use sonic_rs::JsonValueTrait;

const ITERS: usize = 11;

fn parse_eager(json: &str) -> sonic_rs::Value {
    sonic_rs::from_str(json).expect("parses")
}

fn parse_lazy(json: &str) -> sonic_rs::Value {
    let mut de = sonic_rs::Deserializer::from_str(json).use_rawnumber();
    de.deserialize().expect("parses")
}

fn main() {
    println!("## B1 pass-through (parse + serialize)\n");
    println!("| fixture | eager | lazy (rawnumber) |");
    println!("|---|---|---|");
    for shape in [
        Shape::NumberHeavy,
        Shape::EntityHeavy,
        Shape::StringEscapeFree,
        Shape::StringEscapeDense,
    ] {
        for size in [Size::Kb100, Size::Mb1] {
            let json = generate(shape, size);
            let eager = median_time(ITERS, || {
                let v = parse_eager(&json);
                std::hint::black_box(sonic_rs::to_string(&v).unwrap());
            });
            let lazy = median_time(ITERS, || {
                let v = parse_lazy(&json);
                std::hint::black_box(sonic_rs::to_string(&v).unwrap());
            });
            println!(
                "| {}/{} | {eager:?} | {lazy:?} |",
                shape.label(),
                size.label()
            );
        }
    }

    println!("\n## B3 sparse access (parse + read a fraction of number leaves)\n");
    println!("| fixture | access | eager | lazy (rawnumber) |");
    println!("|---|---|---|---|");
    let json = generate(Shape::NumberHeavy, Size::Mb1);
    for percent in [0, 1, 10, 100] {
        let eager = median_time(ITERS, || {
            let v = parse_eager(&json);
            std::hint::black_box(read_numbers(&v, percent));
        });
        let lazy = median_time(ITERS, || {
            let v = parse_lazy(&json);
            std::hint::black_box(read_numbers(&v, percent));
        });
        println!("| number_heavy/1MB | {percent}% | {eager:?} | {lazy:?} |");
    }
}

/// Reads `percent`% of the document's number leaves as f64 (forcing the lazy
/// parse where applicable) and returns their sum.
fn read_numbers(value: &sonic_rs::Value, percent: usize) -> f64 {
    let stride = if percent == 0 {
        usize::MAX
    } else {
        100 / percent
    };
    let mut sum = 0.0;
    let mut index = 0usize;
    visit(value, &mut |leaf| {
        if index.is_multiple_of(stride) {
            sum += leaf.as_f64().unwrap_or(0.0);
        }
        index += 1;
    });
    sum
}

fn visit(value: &sonic_rs::Value, on_number: &mut impl FnMut(&sonic_rs::Value)) {
    use sonic_rs::JsonContainerTrait;
    if let Some(obj) = value.as_object() {
        for (_, v) in obj.iter() {
            visit(v, on_number);
        }
    } else if let Some(arr) = value.as_array() {
        for v in arr.iter() {
            visit(v, on_number);
        }
    } else if value.is_number() {
        on_number(value);
    }
}
