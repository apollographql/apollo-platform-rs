//! Compares the scalar resolver with `serde_yaml`, which types whole-value expansions today.
//! Temporary: once expansions resolve through the resolver, these cases become expected-value
//! tests and `serde_yaml` goes.
//!
//! Set `YAML_DIFFERENTIAL_OUT` to a directory to also write every case's outcome there as
//! Markdown tables.

use saphyr_parser::ScalarStyle;
use serde_json::Value;

use crate::yaml_read::scalar;
use crate::yaml_read::scalar::Scalar;

/// The null, boolean or number `serde_yaml` reads `text` as when it is a plain value, which is
/// how a whole-value expansion is typed today.
fn serde_yaml_coercion(text: &str) -> Option<Value> {
    #[derive(serde::Deserialize)]
    struct Literal {
        value: serde_yaml::Value,
    }

    match serde_yaml::from_str::<Literal>(&format!("value: {text}"))
        .ok()?
        .value
    {
        serde_yaml::Value::Null => Some(Value::Null),
        serde_yaml::Value::Bool(boolean) => Some(Value::Bool(boolean)),
        serde_yaml::Value::Number(number) => crate::yaml_number_to_json(&number).map(Value::Number),
        _ => None,
    }
}

fn saphyr_coercion(text: &str) -> Option<Value> {
    match scalar::resolve(text, ScalarStyle::Plain, None).ok()? {
        Scalar::Null => Some(Value::Null),
        Scalar::Bool(boolean) => Some(Value::Bool(boolean)),
        Scalar::Number(number) => Some(Value::Number(number)),
        Scalar::NonFinite(_) | Scalar::String => None,
    }
}

#[test]
fn expansions_resolve_as_serde_yaml_did() {
    let mut table = String::from("| expansion | serde_yaml | saphyr |\n|---|---|---|\n");
    let mut differences = Vec::new();
    for text in coercion_inputs() {
        let expected = serde_yaml_coercion(text);
        let actual = saphyr_coercion(text);
        table.push_str(&format!("| `{text}` | {expected:?} | {actual:?} |\n"));
        if expected != actual {
            differences.push(format!(
                "`{text}`: serde_yaml {expected:?}; saphyr {actual:?}"
            ));
        }
    }
    write_table("expansions.md", &table);
    assert!(
        differences.is_empty(),
        "resolved differently:\n{}",
        differences.join("\n")
    );
}

fn write_table(name: &str, table: &str) {
    if let Ok(directory) = std::env::var("YAML_DIFFERENTIAL_OUT") {
        std::fs::write(std::path::Path::new(&directory).join(name), table)
            .expect("the table is written");
    }
}

/// Text a whole-value expansion such as `${env.PORT}` could produce.
fn coercion_inputs() -> Vec<&'static str> {
    vec![
        "",
        "true",
        "True",
        "TRUE",
        "tRUE",
        "yes",
        "no",
        "on",
        "off",
        "y",
        "n",
        "null",
        "~",
        "Null",
        "NULL",
        "0",
        "-0",
        "1",
        "+1",
        "-1",
        "017",
        "-017",
        "00",
        "08",
        "0x1F",
        "-0x1F",
        "+0x1F",
        "0X1F",
        "0o17",
        "0b101",
        "-0b101",
        "1_000",
        "1.5",
        "+1.5",
        ".5",
        "5.",
        "1e3",
        "1E3",
        "-1e3",
        "1e400",
        "1e-400",
        ".inf",
        "-.Inf",
        "+.inf",
        ".nan",
        ".NaN",
        "inf",
        "NaN",
        "nan",
        "-",
        "--",
        "---",
        "+",
        ".",
        "..",
        "...",
        "-9223372036854775808",
        "-9223372036854775809",
        "9223372036854775807",
        "18446744073709551615",
        "18446744073709551616",
        "0xFFFFFFFFFFFFFFFF",
        "0x10000000000000000",
        "1.0",
        "-0.0",
        "abc",
        "a.b",
        "1.2.3",
        "~~",
        "_",
        "1__0",
        "2001-12-14",
    ]
}
