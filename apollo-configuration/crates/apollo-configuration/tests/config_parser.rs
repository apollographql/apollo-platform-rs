use std::collections::HashMap;

use apollo_configuration::ConfigError;
use apollo_configuration::ConfigParser;
use apollo_configuration::ConfigParserBuilder;
use apollo_configuration::Draft;
use apollo_configuration::configuration;
use apollo_configuration::expansion::MapVariables;
use apollo_configuration::export_json_schema;
use apollo_configuration::provenance::Injection;
use apollo_redaction::Redacted;
use indoc::indoc;
use serde_json::json;

mod common;
use common::print_miette;

#[configuration]
#[derive(PartialEq)]
struct Upstream {
    #[config(required)]
    url: String,
    #[config(range(min = 1, max = 64))]
    connections: u8,
    password: Redacted<String>,
}

#[configuration]
#[derive(PartialEq)]
struct Config {
    #[config(required)]
    upstream: Upstream,
    retries: Vec<u32>,
}

fn builder() -> ConfigParserBuilder<Config> {
    let variables = HashMap::from([
        ("CONNECTIONS".to_string(), "8".to_string()),
        ("PASSWORD".to_string(), "hunter2".to_string()),
    ]);
    ConfigParser::builder()
        .add_variables(MapVariables(variables))
        .inject([Injection::env(
            &["upstream", "url"],
            json!("http://injected"),
            "UPSTREAM_URL",
        )])
}

/// Documents covering a success and each kind of document error, with the expected outcome.
const DOCUMENTS: [(&str, &str); 5] = [
    (
        indoc! {"
            upstream:
              connections: ${env.CONNECTIONS}
              password: ${env.PASSWORD}
            retries: [1, 2]
        "},
        "Ok",
    ),
    // A secret value in a schema error must stay out of the report.
    (
        indoc! {"
            upstream:
              connections: 100
              password: [not-a-string, s3cret]
        "},
        "ValidationError",
    ),
    ("upstream:\n  tpyo: true", "ValidationError"),
    ("upstream:\n  connections: ${env.MISSING}", "ExpansionError"),
    ("upstream: {}\nretries: [99999999999]", "InvalidValue"),
];

fn outcome(result: &Result<Config, ConfigError>) -> &'static str {
    match result {
        Ok(_) => "Ok",
        Err(ConfigError::ValidationError(_)) => "ValidationError",
        Err(ConfigError::ExpansionError(_)) => "ExpansionError",
        Err(ConfigError::InvalidValue { .. }) => "InvalidValue",
        Err(other) => panic!("unexpected error: {other}"),
    }
}

fn render(result: Result<Config, ConfigError>) -> Result<Config, String> {
    result.map_err(|err| print_miette(&err))
}

fn parse_all(parser: &ConfigParser<Config>) -> Vec<Result<Config, String>> {
    DOCUMENTS
        .iter()
        .map(|(text, _)| render(parser.parse_yaml(text)))
        .collect()
}

#[test]
fn a_supplied_schema_parses_exactly_like_the_generated_one() {
    let supplied = builder()
        .schema(export_json_schema::<Config>())
        .build()
        .unwrap();
    let generated = builder().build().unwrap();

    for (text, expected) in DOCUMENTS {
        let result = supplied.parse_yaml(text);
        assert_eq!(outcome(&result), expected, "{text}");
        let result = render(result);
        assert_eq!(result, render(generated.parse_yaml(text)), "{text}");
        if let Err(report) = result {
            assert!(!report.contains("s3cret"), "{report}");
        }
    }
}

#[test]
fn one_parser_gives_identical_results_across_repeated_parses() {
    let parser = builder().build().unwrap();
    let first = parse_all(&parser);

    for _ in 0..3 {
        assert_eq!(parse_all(&parser), first);
    }
}

#[test]
fn one_parser_gives_identical_results_across_threads() {
    let parser = builder().build().unwrap();
    let expected = parse_all(&parser);

    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4).map(|_| scope.spawn(|| parse_all(&parser))).collect();
        for thread in threads {
            assert_eq!(thread.join().unwrap(), expected);
        }
    });
}

#[test]
fn a_parser_can_be_held_for_the_whole_process() {
    fn assert_send_sync_static<T: Send + Sync + 'static>() {}
    assert_send_sync_static::<ConfigParser<Config>>();
}

#[test]
fn an_error_collector_can_be_shared_across_threads() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<apollo_configuration::ErrorCollector<'static>>();
}

#[test]
fn an_invalid_schema_is_reported_by_build() {
    for schema in [
        json!({ "type": "not-a-real-type" }),
        json!({ "$ref": "urn:apollo:does-not-exist" }),
    ] {
        let err = ConfigParser::<Config>::builder()
            .schema(schema)
            .build()
            .expect_err("an invalid schema must not build");
        assert!(matches!(err, ConfigError::InvalidSchema(_)), "{err}");
    }
}

#[test]
fn a_schema_invalid_under_the_selected_draft_is_reported_by_build() {
    let schema = json!({ "items": [{ "type": "string" }] });

    ConfigParser::<Config>::builder()
        .schema(schema.clone())
        .draft(Draft::Draft7)
        .build()
        .expect("draft 7 accepts tuple-form items");
    let err = ConfigParser::<Config>::builder()
        .schema(schema)
        .draft(Draft::Draft202012)
        .build()
        .expect_err("draft 2020-12 rejects tuple-form items");
    assert!(matches!(err, ConfigError::InvalidSchema(_)), "{err}");
}

#[test]
fn the_draft_selected_at_build_applies_to_every_parse() {
    let mut schema = export_json_schema::<Config>();
    // Draft 7 reads an `items` array as a tuple: only the first element must be a string.
    schema["properties"]["retries"] = json!({ "items": [{ "type": "string" }] });
    let parser = ConfigParser::<Config>::builder()
        .schema(schema)
        .draft(Draft::Draft7)
        .build()
        .unwrap();

    for _ in 0..2 {
        let err = parser
            .parse_yaml(indoc! {"
                upstream:
                  url: http://a
                retries: [1]
            "})
            .unwrap_err();
        assert!(matches!(err, ConfigError::ValidationError(_)), "{err}");
    }
}

#[configuration]
struct Tree {
    #[config(skip_validate)]
    #[allow(unused)]
    value: serde_json::Value,
}

#[test]
fn a_mismatched_container_stays_redacted_across_parses_through_references() {
    let node = json!({
        "type": "object",
        "properties": {
            "password": {"type": "string", "x-apollo-secret": true},
            "child": {"$ref": "#/$defs/Node"}
        }
    });
    for (defs, value) in [
        (
            json!({}),
            json!({"type": "object", "properties": {"child": {
                "type": "object",
                "properties": {"password": {"type": "string", "x-apollo-secret": true}}
            }}}),
        ),
        // Recursive: the secret sits beside a reference back to its own definition.
        (
            json!({"Node": node.clone()}),
            json!({"$ref": "#/$defs/Node"}),
        ),
        // The inner reference resolves against the nested `$id`, not the root.
        (
            json!({"Scoped": {"$id": "scoped/", "$defs": {"Node": node}, "$ref": "#/$defs/Node"}}),
            json!({"$ref": "scoped/"}),
        ),
    ] {
        let parser = ConfigParser::<Tree>::builder()
            .schema(json!({
                "$id": "https://example.test/tree/",
                "$defs": defs,
                "type": "object",
                "properties": {"value": value}
            }))
            .build()
            .unwrap();
        let reports: Vec<_> = (0..3)
            .map(|_| {
                let err = parser
                    .parse_yaml("value:\n  child: [s3cret]\n")
                    .expect_err("a sequence is not an object");
                print_miette(&err)
            })
            .collect();
        assert!(!reports[0].contains("s3cret"), "{}", reports[0]);
        assert!(reports[0].contains("[REDACTED]"), "{}", reports[0]);
        assert!(reports.iter().all(|report| report == &reports[0]));
    }
}
