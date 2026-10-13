//! Compares [`read`] with the `serde_yaml` path that `parse_yaml` uses today, on the same
//! documents and expansion inputs. Temporary: once `parse_yaml` reads through [`read`],
//! these cases become expected-value tests and `serde_yaml` goes.
//!
//! Set `YAML_DIFFERENTIAL_OUT` to a directory to also write every case's outcome there as
//! Markdown tables.

use jsonschema::paths::LazyLocation;
use jsonschema::paths::Location;
use miette::SourceSpan;
use saphyr_parser::ScalarStyle;
use serde_json::Value;

use crate::YamlLocationData;
use crate::YamlToJsonError;
use crate::empty_span;
use crate::yaml_read::ReadError;
use crate::yaml_read::read;
use crate::yaml_read::scalar;
use crate::yaml_read::scalar::Scalar;

/// Documents `serde_yaml` rejected and `saphyr` reads, because their grammars differ.
const ACCEPTED: &[(&str, &str)] = &[
    (
        "empty key",
        "saphyr reads `: a` as a null key, which is then refused as a non-string key",
    ),
    (
        "explicit end only",
        "saphyr reads a lone `...` as an empty stream, so the configuration is empty",
    ),
];

/// Cases with the same message apart from the position it names.
const MOVED: &[(&str, &str)] = &[
    (
        "tag !!int abc",
        "saphyr's scalar span starts after the tag; libyaml's started at it",
    ),
    ("tag !!int 017", "as above"),
    ("tag !!int u64::MAX+1", "as above"),
    ("tag !!int literal block", "as above"),
    ("tag !!float 1e400", "as above"),
    ("tag !!bool yes", "as above"),
    ("tag !!null x", "as above"),
    ("invalid tagged key", "as above"),
    ("error under quoted key", "as above"),
    (
        "tag !!null empty",
        "saphyr places an empty scalar where the next token starts",
    ),
    (
        "alias recursive",
        "the error names the alias rather than the collection it repeats",
    ),
    ("nesting via alias 129", "as above"),
];

#[derive(Debug, Clone, PartialEq)]
enum Outcome {
    Value(Value),
    /// `saphyr` rejected the syntax, before either path reads a value.
    Scan(String),
    /// Rejected while reading, which is `ConfigError::ParseError` today.
    Read(String),
    NonFinite(SourceSpan),
    NonStringKey(SourceSpan),
}

impl Outcome {
    /// The outcome without the position named in a message.
    fn kind(&self) -> String {
        match self {
            Outcome::Value(value) => format!("value {value}"),
            Outcome::Scan(_) => "scan error".into(),
            Outcome::Read(message) => format!("read error: {}", without_position(message)),
            Outcome::NonFinite(span) => format!("non-finite @{}+{}", span.offset(), span.len()),
            Outcome::NonStringKey(span) => {
                format!("non-string key @{}+{}", span.offset(), span.len())
            }
        }
    }
}

impl std::fmt::Display for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Outcome::Scan(message) => write!(f, "scan error: {message}"),
            Outcome::Read(message) => write!(f, "read error: {message}"),
            outcome => f.write_str(&outcome.kind()),
        }
    }
}

fn without_position(message: &str) -> &str {
    message
        .rfind(" at line ")
        .map_or(message, |index| &message[..index])
}

fn serde_yaml_outcome(source: &str) -> Outcome {
    let location_data = match YamlLocationData::parse(source) {
        Ok(data) => data,
        Err(error) => return Outcome::Scan(error.to_string()),
    };
    let instance: serde_yaml::Value = match serde_yaml::from_str(source) {
        Ok(value) => value,
        Err(error) => return Outcome::Read(error.to_string()),
    };
    // As `parse_yaml` does: a tagged null is not an empty document.
    if matches!(instance, serde_yaml::Value::Null) {
        return Outcome::Value(serde_json::json!({}));
    }
    match crate::yaml_to_json(&location_data, LazyLocation::new(), instance) {
        Ok(value) => Outcome::Value(value),
        Err(YamlToJsonError::InvalidNumberError { label, .. }) => Outcome::NonFinite(label),
        Err(YamlToJsonError::InvalidMappingError { label, .. }) => Outcome::NonStringKey(label),
    }
}

fn saphyr_outcome(source: &str) -> Outcome {
    let location_data = match YamlLocationData::parse(source) {
        Ok(data) => data,
        Err(error) => return Outcome::Scan(error.to_string()),
    };
    let span = |location: &Location| {
        location_data
            .resolve_instance_span(location)
            .unwrap_or_else(empty_span)
    };
    match read(source) {
        Ok(value) => Outcome::Value(value),
        Err(ReadError::Yaml(error)) => Outcome::Read(error.to_string()),
        Err(ReadError::NonFinite(location)) => Outcome::NonFinite(span(&location)),
        Err(ReadError::NonStringKey(location)) => Outcome::NonStringKey(span(&location)),
    }
}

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
fn documents_read_as_serde_yaml_did() {
    let mut table =
        String::from("| case | input | serde_yaml | saphyr | same |\n|---|---|---|---|---|\n");
    let mut differences = Vec::new();
    for (name, source) in documents() {
        let expected = serde_yaml_outcome(&source);
        let actual = saphyr_outcome(&source);
        let same = if expected == actual {
            "yes"
        } else if expected.kind() == actual.kind() {
            "position differs"
        } else {
            "**no**"
        };
        table.push_str(&format!(
            "| {name} | `{}` | {} | {} | {same} |\n",
            escape(&source),
            escape(&expected.to_string()),
            escape(&actual.to_string()),
        ));
        let allowed = if expected.kind() == actual.kind() {
            MOVED
        } else {
            ACCEPTED
        };
        if expected != actual && !allowed.iter().any(|(case, _)| *case == name) {
            differences.push(format!("{name}: serde_yaml {expected}; saphyr {actual}"));
        }
    }
    write_table("documents.md", &table);
    assert!(
        differences.is_empty(),
        "read differently:\n{}",
        differences.join("\n")
    );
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

fn escape(text: &str) -> String {
    let text = text.replace('|', "\\|").replace('\n', "⏎");
    match text.char_indices().nth(80) {
        Some((end, _)) => format!("{}… ({} bytes)", &text[..end], text.len()),
        None => text,
    }
}

/// Named documents, covering each rule the reader implements.
fn documents() -> Vec<(&'static str, String)> {
    [values(), duplicates(), limits()].concat()
}

fn named(cases: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    cases
        .iter()
        .map(|(name, text)| (*name, (*text).to_owned()))
        .collect()
}

/// Scalars, tags, keys, documents and aliases.
fn values() -> Vec<(&'static str, String)> {
    let scalars = [
        ("bool true", "true"),
        ("bool false", "false"),
        ("bool True", "True"),
        ("bool TRUE", "TRUE"),
        ("bool tRUE", "tRUE"),
        ("yaml1.1 yes", "yes"),
        ("yaml1.1 no", "no"),
        ("yaml1.1 on", "on"),
        ("yaml1.1 off", "off"),
        ("yaml1.1 y", "y"),
        ("yaml1.1 n", "n"),
        ("null", "null"),
        ("null ~", "~"),
        ("null Null", "Null"),
        ("null NULL", "NULL"),
        ("null nULL", "nULL"),
        ("empty value", ""),
        ("int 0", "0"),
        ("int -0", "-0"),
        ("int i64::MIN", "-9223372036854775808"),
        ("int below i64::MIN", "-9223372036854775809"),
        ("int i64::MAX", "9223372036854775807"),
        ("int u64::MAX", "18446744073709551615"),
        ("int u64::MAX+1", "18446744073709551616"),
        ("int u128 sized", "340282366920938463463374607431768211455"),
        ("int beyond u128", "340282366920938463463374607431768211456"),
        ("hex 0x1F", "0x1F"),
        ("hex 0X1F", "0X1F"),
        ("hex -0x1F", "-0x1F"),
        ("hex +0x1F", "+0x1F"),
        ("hex u64::MAX", "0xFFFFFFFFFFFFFFFF"),
        ("hex beyond u64", "0x10000000000000000"),
        ("hex below i64::MIN", "-0x8000000000000001"),
        ("octal 0o17", "0o17"),
        ("octal -0o17", "-0o17"),
        ("binary 0b101", "0b101"),
        ("binary -0b101", "-0b101"),
        ("leading zero 017", "017"),
        ("leading zero -017", "-017"),
        ("leading zero 00", "00"),
        ("leading zero 017.5", "017.5"),
        ("leading zero 08", "08"),
        ("plus 1", "+1"),
        ("plus plus 1", "++1"),
        ("plus minus 1", "+-1"),
        ("underscore 1_000", "1_000"),
        ("sexagesimal 1:30", "1:30"),
        ("float 1.5", "1.5"),
        ("float 1e3", "1e3"),
        ("float 1E3", "1E3"),
        ("float 1.0", "1.0"),
        ("float -1.5", "-1.5"),
        ("float +1.5", "+1.5"),
        ("float .5", ".5"),
        ("float 5.", "5."),
        ("float -0.0", "-0.0"),
        ("float 1e400 overflow", "1e400"),
        ("float 1e-400 underflow", "1e-400"),
        ("float 0.1 precision", "0.1"),
        ("float many digits", "3.141592653589793238462643383279"),
        ("float .inf", ".inf"),
        ("float +.inf", "+.inf"),
        ("float -.Inf", "-.Inf"),
        ("float .NaN", ".NaN"),
        ("float -.nan", "-.nan"),
        ("rust float inf", "inf"),
        ("rust float NaN", "NaN"),
        ("rust float infinity", "infinity"),
        ("quoted int", "\"1\""),
        ("quoted true", "'true'"),
        ("quoted null", "\"null\""),
        ("quoted .inf", "\".inf\""),
        ("quoted empty", "\"\""),
        ("string", "hello"),
        ("string with colon", "a:b"),
        ("string unicode", "héllo wörld"),
        ("string escaped", "\"tab\\tnewline\\n\\u00e9\""),
        ("timestamp untagged", "2001-12-14t21:59:43.10-05:00"),
        ("tag !!str 1", "!!str 1"),
        ("tag !!str true", "!!str true"),
        ("tag !!int 1", "!!int 1"),
        ("tag !!int quoted", "!!int \"1\""),
        ("tag !!int abc", "!!int abc"),
        ("tag !!int 0x1F", "!!int 0x1F"),
        ("tag !!int 017", "!!int 017"),
        ("tag !!int u64::MAX+1", "!!int 18446744073709551616"),
        ("tag !!float 1", "!!float 1"),
        ("tag !!float 017", "!!float 017"),
        ("tag !!float .inf", "!!float .inf"),
        ("tag !!float 1e400", "!!float 1e400"),
        ("tag !!bool true", "!!bool true"),
        ("tag !!bool yes", "!!bool yes"),
        ("tag !!null ~", "!!null ~"),
        ("tag !!null empty", "!!null"),
        ("tag !!null x", "!!null x"),
        ("tag !!binary", "!!binary aGVsbG8="),
        ("tag !!timestamp", "!!timestamp 2001-12-14"),
        ("tag !!int literal block", "!!int |\n  1\n"),
        ("tag !custom x", "!custom x"),
        ("tag !custom 1", "!custom 1"),
        ("tag !custom quoted 1", "!custom \"1\""),
        ("tag ! 1", "! 1"),
        ("tag verbatim core", "!<tag:yaml.org,2002:int> 1"),
        ("tag verbatim local", "!<!custom> 1"),
        ("tag global scalar", "!<tag:example.com,2000:x> 1"),
        ("tag global seq", "!<tag:example.com,2000:x> [1]"),
        ("tag !custom map", "!custom {a: 1}"),
        ("tag !custom seq", "!custom [1, 2]"),
        ("tag !!map", "!!map {a: 1}"),
        ("tag !!seq", "!!seq [1]"),
        ("flow seq", "[1, two, 3.0, null]"),
        ("flow map", "{a: 1, b: [x]}"),
    ]
    .map(|(name, text)| (name, format!("v: {text}\n")));
    let mut cases: Vec<_> = scalars.into();
    cases.extend(named(&[
        ("block literal", "v: |\n  line one\n  line two\n"),
        ("block literal strip", "v: |-\n  line one\n  line two\n"),
        ("block literal keep", "v: |+\n  line one\n\n"),
        ("block folded", "v: >\n  folded\n  text\n\n  para\n"),
        ("block literal number", "v: |\n  1\n"),
        ("multi-line plain", "v: one\n  two\n"),
        ("multi-line plain number", "v: 1\n  2\n"),
        (
            "merge key",
            "base: &b {a: 1, b: 2}\nderived:\n  <<: *b\n  b: 3\n",
        ),
        ("merge key scalar", "z:\n  <<: 1\n"),
        ("tagged key", "!custom a: 1\n"),
        ("tagged int key", "!custom 1: a\n"),
        ("tag on own line", "!custom\na: 1\n"),
        ("string key !!str 1", "!!str 1: a\n"),
        ("invalid tagged key", "!!int x: 1\n"),
        ("quoted int key", "\"1\": a\n"),
        ("int key", "1: a\n"),
        ("bool key", "true: a\n"),
        ("null key", "~: a\n"),
        ("empty key", ": a\n"),
        ("float key", "1.5: a\n"),
        ("nan key", ".nan: a\n"),
        ("complex key seq", "? [a]\n: b\n"),
        ("complex key map", "? {a: 1}\n: b\n"),
        ("nan in complex key", "? [.nan]\n: b\n"),
        ("nan under int key", "{1: .nan}\n"),
        ("nested int key", "outer:\n  inner:\n    1: a\n"),
        ("int key in seq", "list:\n  - ok: 1\n  - 2: x\n"),
        ("nan nested", "outer:\n  list: [1, .nan]\n"),
        ("nan then int key", "a: .nan\n1: b\n"),
        ("int key then nan", "1: b\na: .nan\n"),
        ("error under quoted key", "\"a b\":\n  c: !!int x\n"),
        ("empty document", ""),
        ("whitespace only", "   \n\n"),
        ("comment only", "# just a comment\n"),
        ("explicit empty document", "---\n"),
        ("explicit end only", "...\n"),
        ("explicit document", "---\na: 1\n...\n"),
        ("null document", "null\n"),
        ("tilde document", "~\n"),
        ("scalar document", "hello\n"),
        ("number document", "42\n"),
        ("nan document", ".nan\n"),
        ("sequence document", "- a\n- b\n"),
        ("directive", "%YAML 1.2\n---\na: 1\n"),
        ("yaml 1.1 directive", "%YAML 1.1\n---\na: yes\n"),
        (
            "tag directive global",
            "%TAG !e! tag:example.com,2000:\n---\na: !e!thing 1\n",
        ),
        (
            "tag directive core",
            "%TAG !y! tag:yaml.org,2002:\n---\na: !y!str 1\n",
        ),
        ("alias to scalar", "a: &x hello\nb: *x\n"),
        ("alias to number", "a: &x 1\nb: *x\n"),
        ("alias to mapping", "a: &x {k: v}\nb: *x\n"),
        ("alias to sequence", "a: &x [1, 2]\nb: *x\n"),
        ("alias as key", "a: &k key\n*k : value\n"),
        ("alias to int as key", "a: &k 1\n*k : value\n"),
        ("alias undefined", "a: *nope\n"),
        ("alias to nan", "a: &x .nan\nb: *x\n"),
        ("anchor redefined", "a: &x 1\nb: &x 2\nc: *x\n"),
        ("alias recursive", "a: &x [*x]\n"),
        ("tab in value", "a: x\ty\n"),
        ("crlf", "a: 1\r\nb: two\r\n"),
        ("escaped bell", "a: \"\\a\"\n"),
        ("nul escape", "a: \"\\0\"\n"),
        ("lone surrogate escape", "a: \"\\ud800\"\n"),
        ("non-ascii key", "ключ: значение\n"),
        ("non-ascii before int key", "é: ü\nouter:\n  1: a\n"),
        ("non-ascii before nan", "é: ü\nouter: .inf\n"),
        ("tab indentation", "a:\n\tb: 1\n"),
        ("unclosed flow", "a: [1, 2\n"),
        ("bad indentation", "a: 1\n  b: 2\n"),
    ]));
    cases
}

/// Keys that collide or look as if they might, tags that set nodes apart, and second
/// documents.
fn duplicates() -> Vec<(&'static str, String)> {
    named(&[
        ("tagged null document", "!x ~\n"),
        ("two documents", "a: 1\n---\nb: 2\n"),
        ("two empty documents", "---\n---\n"),
        ("three documents", "---\na: 1\n---\nb: 2\n---\nc: 3\n"),
        ("second document invalid int key", "a: 1\n---\n1: b\n"),
        ("second document invalid tag", "a: 1\n---\nb: !!int x\n"),
        ("duplicate key", "a: 1\na: 2\n"),
        ("duplicate nested key", "outer:\n  a: 1\n  a: 2\n"),
        ("duplicate key in seq", "list:\n  - a: 1\n    a: 2\n"),
        ("duplicate key in root seq", "- {a: 1, a: 2}\n"),
        ("duplicate key in flow map", "outer: {a: 1, a: 2}\n"),
        ("duplicate key quoted vs plain", "a: 1\n\"a\": 2\n"),
        ("duplicate key !!str", "a: 1\n!!str a: 2\n"),
        ("duplicate !!str int key", "!!str 1: a\n\"1\": b\n"),
        ("duplicate int key", "1: a\n1: b\n"),
        ("duplicate int key 0x1/1", "1: a\n0x1: b\n"),
        ("duplicate zero key -0/0", "-0: a\n0: b\n"),
        ("duplicate float key 0.0/-0.0", "0.0: a\n-0.0: b\n"),
        ("float and int keys", "1.0: a\n1: b\n"),
        ("duplicate null key", "~: a\nnull: b\n"),
        ("duplicate bool key", "true: a\nTrue: b\n"),
        ("duplicate nan key", ".nan: a\n.NaN: b\n"),
        ("duplicate seq key", "? [a]\n: 1\n? [a]\n: 2\n"),
        (
            "duplicate map key reordered",
            "? {a: 1, b: 2}\n: 1\n? {b: 2, a: 1}\n: 2\n",
        ),
        (
            "duplicate key before invalid value",
            "a: 1\na: {b: 1, b: 2}\n",
        ),
        ("duplicate key after nan", "x: .nan\na: 1\na: 2\n"),
        ("local tag key vs plain", "{!x a: 1, a: 2}\n"),
        ("local tag key same tag", "{!x a: 1, !x a: 2}\n"),
        ("local tag key other tag", "{!x a: 1, !y a: 2}\n"),
        ("tagged first block key", "!custom a: 1\na: 2\n"),
        ("error under hex key", "0x10: {a: 1, a: 2}\n"),
        ("error under complex key", "? [x]\n: {a: 1, a: 2}\n"),
        ("error under alias key", "a: &k x\n*k : {a: 1, a: 2}\n"),
        ("duplicate then second document", "a: 1\na: 2\n---\nb: 2\n"),
        ("alias duplicate key", "a: &k a\n*k : value\n"),
        (
            "non-ascii before duplicate",
            "é: ü\nouter:\n  a: 1\n  a: 2\n",
        ),
    ])
}

/// Nesting and alias expansion near and past the limits.
fn limits() -> Vec<(&'static str, String)> {
    vec![
        ("nesting 128", nested_flow(127)),
        ("nesting 129", nested_flow(128)),
        ("nesting block 129", nested_block(129)),
        ("nesting via alias 128", nested_via_alias(97)),
        ("nesting via alias 129", nested_via_alias(98)),
        ("repetition small", laughs(3, 3)),
        ("repetition limit", laughs(4, 10)),
        ("repetition past the limit", laughs(5, 10)),
        (
            "repetition then duplicate",
            format!("{}l0: again\n", laughs(4, 10)),
        ),
        (
            "duplicate then repetition",
            format!("a: 1\na: 2\n{}", laughs(4, 10)),
        ),
    ]
}

/// `depth` sequences around a value, plus the root mapping.
fn nested_flow(depth: usize) -> String {
    format!("v: {}1{}\n", "[".repeat(depth), "]".repeat(depth))
}

fn nested_block(depth: usize) -> String {
    let mut text = String::new();
    for level in 0..depth {
        text.push_str(&"  ".repeat(level));
        text.push_str("k:\n");
    }
    text.push_str(&"  ".repeat(depth));
    text.push_str("v: 1\n");
    text
}

/// 30 sequences nested in an anchor, aliased under `depth` more.
fn nested_via_alias(depth: usize) -> String {
    format!(
        "a: &deep {}1{}\nb: {}*deep{}\n",
        "[".repeat(30),
        "]".repeat(30),
        "[".repeat(depth),
        "]".repeat(depth)
    )
}

/// Each level is a list of `width` aliases to the previous level.
fn laughs(levels: usize, width: usize) -> String {
    let mut text = String::from("l0: &l0 [lol]\n");
    for level in 1..=levels {
        let aliases = vec![format!("*l{}", level - 1); width].join(", ");
        text.push_str(&format!("l{level}: &l{level} [{aliases}]\n"));
    }
    text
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
