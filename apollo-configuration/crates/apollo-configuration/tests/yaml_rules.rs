//! How a configuration document is read from YAML, before any schema applies.

use std::sync::LazyLock;

mod common;

use apollo_configuration::ConfigError;
use apollo_configuration::ConfigParser;
use apollo_configuration::Configuration;
use apollo_configuration::Validate;
use miette::Diagnostic as _;
use schemars::JsonSchema;
use serde::Deserialize;

/// Accepts any document, so each case shows what the reader produced.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(transparent)]
struct Document(serde_json::Value);

impl Validate for Document {}
impl Configuration for Document {}

static PARSER: LazyLock<ConfigParser<Document>> =
    LazyLock::new(|| ConfigParser::builder().build().unwrap());

/// The document as JSON, or the error variant with its message.
fn read(text: &str) -> String {
    match PARSER.parse_yaml(text) {
        Ok(Document(value)) => value.to_string(),
        Err(ConfigError::ParseError(error)) => format!("ParseError: {error}"),
        Err(error @ ConfigError::JsonConversionError(_)) => {
            format!("{}: {error}", error.code().unwrap())
        }
        Err(other) => panic!("{text:?}: {other:?}"),
    }
}

#[track_caller]
fn assert_reads(cases: &[(&str, &str)]) {
    let mut mismatches = Vec::new();
    for (text, expected) in cases {
        let actual = read(text);
        if actual != *expected {
            mismatches.push(format!(
                "{text:?}\n  expected: {expected}\n  actual:   {actual}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn documents() {
    assert_reads(&[
        ("", "{}"),
        ("# comment\n", "{}"),
        ("  \n", "{}"),
        ("---\n", "{}"),
        ("null\n", "{}"),
        ("~\n", "{}"),
        ("\u{feff}a: 1\n", r#"{"a":1}"#),
        ("\u{feff}# comment\na: 1\n", r#"{"a":1}"#),
        (
            "a: 1\n---\nb: 2\n",
            "ParseError: deserializing from YAML containing more than one document is not supported",
        ),
        (
            "---\na: 1\n---\n",
            "ParseError: deserializing from YAML containing more than one document is not supported",
        ),
    ]);
}

#[test]
fn nulls_and_booleans() {
    assert_reads(&[
        ("v:\n", r#"{"v":null}"#),
        ("v: null\n", r#"{"v":null}"#),
        ("v: Null\n", r#"{"v":null}"#),
        ("v: NULL\n", r#"{"v":null}"#),
        ("v: ~\n", r#"{"v":null}"#),
        ("v: nULL\n", r#"{"v":"nULL"}"#),
        ("v: true\n", r#"{"v":true}"#),
        ("v: True\n", r#"{"v":true}"#),
        ("v: TRUE\n", r#"{"v":true}"#),
        ("v: false\n", r#"{"v":false}"#),
        ("v: False\n", r#"{"v":false}"#),
        ("v: FALSE\n", r#"{"v":false}"#),
        ("v: tRUE\n", r#"{"v":"tRUE"}"#),
        ("v: yes\n", r#"{"v":"yes"}"#),
        ("v: no\n", r#"{"v":"no"}"#),
        ("v: on\n", r#"{"v":"on"}"#),
        ("v: off\n", r#"{"v":"off"}"#),
        ("v: y\n", r#"{"v":"y"}"#),
        ("v: n\n", r#"{"v":"n"}"#),
    ]);
}

#[test]
fn integers() {
    assert_reads(&[
        ("v: 0\n", r#"{"v":0}"#),
        ("v: -1\n", r#"{"v":-1}"#),
        ("v: +1\n", r#"{"v":1}"#),
        ("v: -9223372036854775808\n", r#"{"v":-9223372036854775808}"#),
        ("v: 18446744073709551615\n", r#"{"v":18446744073709551615}"#),
        (
            "v: 18446744073709551616\n",
            "ParseError: v: invalid type: integer `18446744073709551616` as u128, expected any YAML value at line 1 column 4",
        ),
        (
            "v: -9223372036854775809\n",
            "ParseError: v: invalid type: integer `-9223372036854775809` as i128, expected any YAML value at line 1 column 4",
        ),
        (
            "v: 340282366920938463463374607431768211456\n",
            r#"{"v":3.402823669209385e+38}"#,
        ),
        ("v: 0x1F\n", r#"{"v":31}"#),
        ("v: -0x1F\n", r#"{"v":-31}"#),
        ("v: 0o17\n", r#"{"v":15}"#),
        ("v: +0o17\n", r#"{"v":15}"#),
        ("v: 0b101\n", r#"{"v":5}"#),
        ("v: -0b101\n", r#"{"v":-5}"#),
        ("v: 0X1F\n", r#"{"v":"0X1F"}"#),
        ("v: 0O17\n", r#"{"v":"0O17"}"#),
        ("v: 0B101\n", r#"{"v":"0B101"}"#),
        ("v: 017\n", r#"{"v":"017"}"#),
        ("v: 08\n", r#"{"v":"08"}"#),
        ("v: -017\n", r#"{"v":"-017"}"#),
        ("v: 1_000\n", r#"{"v":"1_000"}"#),
        ("v: 1:30\n", r#"{"v":"1:30"}"#),
    ]);
}

#[test]
fn floats() {
    assert_reads(&[
        ("v: 1.5\n", r#"{"v":1.5}"#),
        ("v: 1e3\n", r#"{"v":1000.0}"#),
        ("v: .5\n", r#"{"v":0.5}"#),
        ("v: 5.\n", r#"{"v":5.0}"#),
        ("v: +1.5\n", r#"{"v":1.5}"#),
        ("v: 1e400\n", r#"{"v":"1e400"}"#),
        (".iNf\n", r#"".iNf""#),
        ("v: .iNf\n", r#"{"v":".iNf"}"#),
        ("v: .Nan\n", r#"{"v":".Nan"}"#),
        ("v: -.nan\n", r#"{"v":"-.nan"}"#),
    ]);
    let unsupported = |text| {
        (
            text,
            "apollo::configuration::invalid_number: unsupported value",
        )
    };
    assert_reads(&[
        unsupported("v: .inf\n"),
        unsupported("v: .Inf\n"),
        unsupported("v: .INF\n"),
        unsupported("v: -.inf\n"),
        unsupported("v: +.inf\n"),
        unsupported("v: .nan\n"),
        unsupported("v: .NaN\n"),
        unsupported("v: .NAN\n"),
    ]);
}

#[test]
fn strings() {
    assert_reads(&[
        ("hello\n", r#""hello""#),
        ("- a\n", r#"["a"]"#),
        ("v: \"1\"\n", r#"{"v":"1"}"#),
        ("v: 'true'\n", r#"{"v":"true"}"#),
        ("v: \"null\"\n", r#"{"v":"null"}"#),
        ("v: |\n  1\n", r#"{"v":"1\n"}"#),
        ("v: >\n  1\n", r#"{"v":"1\n"}"#),
    ]);
}

#[test]
fn tags() {
    assert_reads(&[
        ("v: !!str 1\n", r#"{"v":"1"}"#),
        ("v: !!int '5'\n", r#"{"v":5}"#),
        ("v: !!int \"5\"\n", r#"{"v":5}"#),
        (
            "v: !!int |\n  5\n",
            r#"ParseError: v: invalid value: string "5\n", expected an integer at line 1 column 4"#,
        ),
        (
            "v: !!int abc\n",
            r#"ParseError: v: invalid value: string "abc", expected an integer at line 1 column 4"#,
        ),
        ("v: !!float 1\n", r#"{"v":1.0}"#),
        ("v: !!bool true\n", r#"{"v":true}"#),
        (
            "v: !!bool yes\n",
            r#"ParseError: v: invalid value: string "yes", expected a boolean at line 1 column 4"#,
        ),
        ("v: !!null ~\n", r#"{"v":null}"#),
        ("v: !!null Null\n", r#"{"v":null}"#),
        (
            "v: !!null\n",
            r#"ParseError: v: invalid value: string "", expected null at line 1 column 4"#,
        ),
        (
            "v: !!null ''\n",
            r#"ParseError: v: invalid value: string "", expected null at line 1 column 4"#,
        ),
        (
            "v: !!null x\n",
            r#"ParseError: v: invalid value: string "x", expected null at line 1 column 4"#,
        ),
        ("v: !!binary aGVsbG8=\n", r#"{"v":"aGVsbG8="}"#),
        ("v: !!timestamp 2001-12-14\n", r#"{"v":"2001-12-14"}"#),
        ("v: !<tag:yaml.org,2002:int> '5'\n", r#"{"v":5}"#),
        ("v: !custom 1\n", r#"{"v":1}"#),
        ("!custom a: 1\n", r#"{"a":1}"#),
        ("v: !<tag:example.com,2000:x> 1\n", r#"{"v":"1"}"#),
        ("v: !<tag:example.com,2000:x> [1]\n", r#"{"v":[1]}"#),
        (
            "%TAG !e! tag:example.com,2000:\n---\nv: !e!x 1\n",
            r#"{"v":"1"}"#,
        ),
        ("!!str 1: a\n", r#"{"1":"a"}"#),
    ]);
}

#[test]
fn keys() {
    let unsupported = |text| {
        (
            text,
            "apollo::configuration::invalid_mapping: unsupported key",
        )
    };
    assert_reads(&[
        unsupported("1: a\n"),
        unsupported("true: a\n"),
        unsupported("~: a\n"),
        unsupported("? [a]\n: b\n"),
        unsupported("outer:\n  1: a\n"),
    ]);
    assert_reads(&[
        (
            "a: 1\na: 2\n",
            r#"ParseError: duplicate entry with key "a""#,
        ),
        (
            "a: 1\n\"a\": 2\n",
            r#"ParseError: duplicate entry with key "a""#,
        ),
        ("1: a\n0x1: b\n", "ParseError: duplicate entry with key 1"),
        (
            "outer:\n  a: 1\n  a: 2\n",
            r#"ParseError: outer: duplicate entry with key "a" at line 2 column 3"#,
        ),
        (
            "base: &b {a: 1}\nderived:\n  <<: *b\n",
            r#"{"base":{"a":1},"derived":{"<<":{"a":1}}}"#,
        ),
    ]);
}

#[test]
fn limits() {
    let nested = |depth: usize| format!("v: {}1{}\n", "[".repeat(depth), "]".repeat(depth));
    let laughs = |levels: usize| {
        let mut text = String::from("l0: &l0 [lol]\n");
        for level in 1..=levels {
            let aliases = vec![format!("*l{}", level - 1); 10].join(", ");
            text.push_str(&format!("l{level}: &l{level} [{aliases}]\n"));
        }
        text
    };
    // The mapping counts towards the depth, so 127 sequences inside it reach the limit of 128.
    let deepest = format!("{{\"v\":{}1{}}}", "[".repeat(127), "]".repeat(127));
    assert_reads(&[
        ("a: &x hello\nb: *x\n", r#"{"a":"hello","b":"hello"}"#),
        (
            "a: &x [*x]\n",
            "ParseError: recursion limit exceeded at line 1 column 4",
        ),
        (&nested(127), &deepest),
        (
            &nested(128),
            "ParseError: recursion limit exceeded at line 1 column 131",
        ),
    ]);
    assert!(read(&laughs(3)).starts_with('{'));
    assert_reads(&[(
        &laughs(4),
        "ParseError: repetition limit exceeded at byte 220 line 5 column 30",
    )]);
}

#[test]
fn control_characters() {
    assert_reads(&[
        (
            "a: \"\u{7}\"\n",
            "ParseError: control characters are not allowed at position 4",
        ),
        (
            "\u{7}a: 1\n",
            "ParseError: control characters are not allowed",
        ),
        (
            "a: x\u{7f}y\n",
            "ParseError: control characters are not allowed at position 4",
        ),
        (
            "a: x\u{fffe}y\n",
            "ParseError: control characters are not allowed at position 4",
        ),
        ("a: \"\\a\"\n", r#"{"a":"\u0007"}"#),
    ]);
}

#[test]
fn next_line_is_a_line_break() {
    assert_reads(&[
        (
            "v: a\u{85}b\n",
            "ParseError: could not find expected ':' at line 3 column 1, while scanning a simple key at line 2 column 1",
        ),
        ("v: a\u{85}\n", r#"{"v":"a"}"#),
        ("v: \"a\u{85}b\"\n", r#"{"v":"a b"}"#),
        ("v: x\n\u{85}w: y\n", r#"{"v":"x","w":"y"}"#),
    ]);
}

#[test]
fn syntax_errors() {
    assert_reads(&[
        (
            "...\n",
            "ParseError: did not find expected node content, while parsing a block node",
        ),
        (
            ": a\n",
            "ParseError: did not find expected key, while parsing a block mapping",
        ),
        (
            "a: [\n",
            "ParseError: while parsing a node, did not find expected node content at byte 5 line 2 column 1",
        ),
        (
            "a: 1\n  b: 2\n",
            "ParseError: mapping values are not allowed in this context at byte 8 line 2 column 4",
        ),
    ]);
}

/// The byte offset each parse error labels, where the document has one.
fn labelled_offset(text: &str) -> Option<usize> {
    let Err(error @ ConfigError::ParseError(_)) = PARSER.parse_yaml(text) else {
        panic!("{text:?} should fail to parse");
    };
    let mut labels = error.labels().into_iter().flatten();
    labels.next().map(|label| label.offset())
}

#[test]
fn parse_errors_label_where_reading_stopped() {
    // Each document starts with a two-byte character, so a character count would be one short.
    assert_eq!(labelled_offset("é: !!int x\n"), Some(4));
    assert_eq!(labelled_offset("é: [\n"), Some(6));
    assert_eq!(labelled_offset("é: 1\n  b: 2\n"), Some(9));
    assert_eq!(labelled_offset("é:\n  a: 1\n  a: 2\n"), Some(6));
    // yaml_serde places these nowhere, or at the start of the document, so they have no label.
    assert_eq!(labelled_offset("a: 1\na: 2\n"), None);
    assert_eq!(labelled_offset("v: \"é\u{7}\"\n"), None);
    assert_eq!(labelled_offset("v: é\n---\nb: 2\n"), None);
}

/// Parse errors stop reading before these fields are used.
#[allow(dead_code)]
#[derive(Debug, Deserialize, JsonSchema)]
struct WithSecret {
    password: apollo_redaction::Redacted<String>,
    outer: serde_json::Value,
}

impl Validate for WithSecret {}
impl Configuration for WithSecret {}

#[allow(dead_code)]
#[derive(Debug, Deserialize, JsonSchema)]
struct Database {
    password: apollo_redaction::Redacted<String>,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize, JsonSchema)]
struct WithNestedSecret {
    db: Database,
}

impl Validate for WithNestedSecret {}
impl Configuration for WithNestedSecret {}

fn parse_error<T: Configuration + std::fmt::Debug>(text: &str) -> ConfigError {
    let error = ConfigParser::<T>::builder()
        .build()
        .unwrap()
        .parse_yaml(text)
        .unwrap_err();
    let ConfigError::ParseError(_) = &error else {
        panic!("{error:?}");
    };
    error
}

/// The whole of the document copy attached to `error`, if it has one.
fn attached_source(error: &ConfigError) -> Option<String> {
    let source = error.source_code()?;
    let contents = source.read_span(&(0, 0).into(), 0, usize::MAX).unwrap();
    Some(String::from_utf8_lossy(contents.data()).into_owned())
}

#[test]
fn parse_errors_show_the_document_with_secrets_hidden() {
    let error = parse_error::<WithSecret>("password: hunter2-private\nouter: !!int abc\n");
    let report = common::print_miette(&error);
    assert!(!report.contains("hunter2-private"), "{report}");
    assert!(report.contains("password: [REDACTED]"), "{report}");
    // The label is carried over to the redacted copy, where the tag starts earlier.
    let redacted = "password: [REDACTED]\nouter: !!int abc\n";
    assert_eq!(attached_source(&error).as_deref(), Some(redacted));
    let label = error.labels().unwrap().next().unwrap();
    assert_eq!(label.offset(), redacted.find("!!int").unwrap());
}

#[test]
fn a_repeated_secret_key_attaches_no_document() {
    // Only one value under a repeated key has a known position, so the other cannot be hidden.
    let nested = parse_error::<WithNestedSecret>("db:\n  password: first\n  password: second\n");
    let top_level = parse_error::<WithSecret>("password: first\npassword: second\nouter: 1\n");
    for error in [nested, top_level] {
        let report = common::print_miette(&error);
        let source = attached_source(&error).unwrap_or_default();
        for value in ["first", "second"] {
            assert!(!report.contains(value), "{report}");
            assert!(!source.contains(value), "{source}");
        }
    }
}

#[test]
fn a_second_document_attaches_no_document() {
    for text in [
        "password: first\n---\npassword: second\n",
        // The second document repeats a key, so saphyr stops reading after the first one.
        "password: first\n---\npassword: second\npassword: third\n",
    ] {
        let error = parse_error::<WithSecret>(text);
        let report = common::print_miette(&error);
        let source = attached_source(&error).unwrap_or_default();
        for value in ["first", "second", "third"] {
            assert!(!report.contains(value), "{report}");
            assert!(!source.contains(value), "{source}");
        }
    }
}

#[test]
fn a_byte_order_mark_does_not_stop_secrets_being_hidden() {
    let error = parse_error::<WithSecret>("\u{feff}outer: !!int abc\npassword: hunter2\n");
    let report = common::print_miette(&error);
    assert!(!report.contains("hunter2"), "{report}");
    assert!(report.contains("password: [REDACTED]"), "{report}");
    let redacted = "\u{feff}outer: !!int abc\npassword: [REDACTED]\n";
    assert_eq!(attached_source(&error).as_deref(), Some(redacted));
    let label = error.labels().unwrap().next().unwrap();
    assert_eq!(label.offset(), redacted.find("!!int").unwrap());

    // `parse_errors_do_not_quote_a_secret_value` checks this input's message.
    let error = parse_error::<WithSecret>("\u{feff}password: !!int hunter2\nouter: 1\n");
    let source = attached_source(&error).unwrap_or_default();
    assert!(!source.contains("hunter2"), "{source}");
}

fn secret_parse_error(parser: &ConfigParser<WithSecret>, text: &str) -> (String, String) {
    let error = parser.parse_yaml(text).unwrap_err();
    let ConfigError::ParseError(_) = &error else {
        panic!("{error:?}");
    };
    assert!(
        error
            .labels()
            .is_some_and(|mut labels| labels.next().is_some())
    );
    (error.to_string(), common::print_miette(&error))
}

#[test]
fn parse_errors_do_not_quote_a_secret_value() {
    let parser = ConfigParser::<WithSecret>::builder().build().unwrap();
    let (message, report) = secret_parse_error(&parser, "password: !!int hunter2\nouter: 1\n");
    assert_eq!(
        message,
        "failed to read value at line 1 column 11 (message withheld: the value is secret)"
    );
    assert!(!report.contains("hunter2"), "{report}");
    assert!(report.contains("password: !!int [REDACTED]"), "{report}");

    for text in [
        "password: !!bool hunter2\nouter: 1\n",
        "password: !!float hunter2\nouter: 1\n",
        "password: !!null hunter2\nouter: 1\n",
        "password: !!int 'hunter2'\nouter: 1\n",
        "password: !!int\n  hunter2\nouter: 1\n",
        "password: &x !!int hunter2\nouter: 1\n",
        // The anchor is read, and fails, before the secret field that aliases it.
        "outer: &x !!int hunter2\npassword: *x\n",
        // A byte order mark is not part of the first key.
        "\u{feff}password: !!int hunter2\nouter: 1\n",
    ] {
        let (message, report) = secret_parse_error(&parser, text);
        assert!(!message.contains("hunter2"), "{text:?}: {message}");
        assert!(!report.contains("hunter2"), "{text:?}: {report}");
        assert!(report.contains("[REDACTED]"), "{text:?}: {report}");
    }
}

#[test]
fn parse_errors_do_not_quote_a_value_the_supplied_schema_marks_secret() {
    let parser = ConfigParser::<WithSecret>::builder()
        .schema(serde_json::json!({
            "type": "object",
            "properties": {
                "password": {"x-apollo-secret": true},
                "outer": {"x-apollo-secret": true}
            }
        }))
        .build()
        .unwrap();
    let (message, report) = secret_parse_error(&parser, "outer: !!int hunter2\npassword: x\n");
    assert_eq!(
        message,
        "failed to read value at line 1 column 8 (message withheld: the value is secret)"
    );
    assert!(!report.contains("hunter2"), "{report}");
    assert!(report.contains("outer: !!int [REDACTED]"), "{report}");
}

#[test]
fn parse_errors_at_a_public_value_keep_their_message() {
    let parser = ConfigParser::<WithSecret>::builder().build().unwrap();
    for (text, expected) in [
        (
            "outer: !!int hunter2\npassword: x\n",
            r#"outer: invalid value: string "hunter2", expected an integer at line 1 column 8"#,
        ),
        (
            "outer: {a: !!int x, b: 1}\npassword: hunter2\n",
            r#"outer.a: invalid value: string "x", expected an integer at line 1 column 12"#,
        ),
    ] {
        let (message, _) = secret_parse_error(&parser, text);
        assert_eq!(message, expected, "{text:?}");
    }
}

#[test]
fn without_positions_the_message_is_withheld_when_the_schema_marks_a_secret() {
    // A repeated key or a second document leaves no positions to tell secret values from public
    // ones. Without a secret in the schema the message is kept, as `keys` pins.
    const REPEATED: &str = "a key is repeated";
    const UNREADABLE: &str = "failed to read value";
    let parser = ConfigParser::<WithSecret>::builder().build().unwrap();
    for (text, kind, position) in [
        // yaml_serde quotes a duplicate key, which is part of the secret value here. It places the
        // error at the start of the mapping that repeats the key.
        (
            "password: {hunter2: 1, hunter2: 2}\nouter: 1\n",
            REPEATED,
            " at line 1 column 11",
        ),
        (
            "password:\n  hunter2: 1\n  hunter2: 2\nouter: 1\n",
            REPEATED,
            " at line 2 column 3",
        ),
        (
            "outer: {hunter2: 1, hunter2: 2}\npassword: x\n",
            REPEATED,
            " at line 1 column 8",
        ),
        // The document's own mapping starts at line 1 column 1, which is no position at all.
        ("outer: 1\npassword: x\nouter: 2\n", REPEATED, ""),
        // The secret fails to read before yaml_serde reaches the repeated key.
        (
            "password: !!int hunter2\nouter: 1\nouter: 2\n",
            UNREADABLE,
            " at line 1 column 11",
        ),
        // A value that reads like yaml_serde's wording for a repeated key is still just a value.
        (
            "password: !!int 'hunter2: duplicate entry with key'\nouter: 1\nouter: 2\n",
            UNREADABLE,
            " at line 1 column 11",
        ),
        // yaml_serde refuses a second document without reading its values.
        ("outer: 1\n---\npassword: hunter2\n", UNREADABLE, ""),
        // saphyr stops at the repeated key, so no document records positions.
        (
            "password: hunter2\n---\npassword: second\npassword: third\n",
            UNREADABLE,
            "",
        ),
    ] {
        let error = parser.parse_yaml(text).unwrap_err();
        let ConfigError::ParseError(_) = &error else {
            panic!("{error:?}");
        };
        let withheld = if kind == REPEATED { "key" } else { "message" };
        assert_eq!(
            error.to_string(),
            format!("{kind}{position} ({withheld} withheld: the document may hold secret values)"),
            "{text:?}"
        );
        assert!(
            !common::print_miette(&error).contains("hunter2"),
            "{text:?}"
        );
        assert_eq!(attached_source(&error), None, "{text:?}");
    }
}

#[test]
fn a_secret_written_inline_is_replaced_whole() {
    for (text, redacted) in [
        (
            "password: {a: hunter2}\nouter: !!int x\n",
            "password: [REDACTED]\nouter: !!int x\n",
        ),
        (
            "password: [hunter2, b]\nouter: !!int x\n",
            "password: [REDACTED]\nouter: !!int x\n",
        ),
        (
            "password: {a: [hunter2, {b: '}'}], c: \"]\"} # }\nouter: !!int x\n",
            "password: [REDACTED] # }\nouter: !!int x\n",
        ),
        (
            "password: [\n  hunter2,\n  {a: b}\n]\nouter: !!int x\n",
            "password: [REDACTED]\n\n\n\nouter: !!int x\n",
        ),
        (
            "password: {a: 'it''s } hunter2'}\nouter: !!int x\n",
            "password: [REDACTED]\nouter: !!int x\n",
        ),
        (
            "password: ['a''] hunter2']\nouter: !!int x\n",
            "password: [REDACTED]\nouter: !!int x\n",
        ),
        // `a:'x` is one plain scalar: the quote does not start a quoted one.
        (
            "password: {a:'hunter2}\nouter: !!int x\n",
            "password: [REDACTED]\nouter: !!int x\n",
        ),
        // After a quoted key it does.
        (
            "password: {\"a\":'}', b: hunter2}\nouter: !!int x\n",
            "password: [REDACTED]\nouter: !!int x\n",
        ),
        // A verbatim tag may contain brackets.
        (
            "password: {a: !<tag:x[> hunter2}\nouter: !!int x\n",
            "password: [REDACTED]\nouter: !!int x\n",
        ),
    ] {
        let error = parse_error::<WithSecret>(text);
        let report = common::print_miette(&error);
        assert!(!report.contains("hunter2"), "{text:?}\n{report}");
        assert_eq!(
            attached_source(&error).as_deref(),
            Some(redacted),
            "{text:?}"
        );
    }
    let error = parse_error::<WithNestedSecret>("db: {password: {a: hunter2}}\nx: !!int y\n");
    assert_eq!(
        attached_source(&error).as_deref(),
        Some("db: {password: [REDACTED]}\nx: !!int y\n")
    );
}
