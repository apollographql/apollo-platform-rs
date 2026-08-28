use std::collections::HashMap;

use apollo_configuration::ErrorCollector;
use apollo_configuration::Overridable;
use apollo_configuration::ParseYamlOptions;
use apollo_configuration::Validate;
use apollo_configuration::configuration;
use apollo_configuration::expansion::MapVariables;
use apollo_configuration::parse_yaml;
use miette::EyreContext as _;
use schemars::JsonSchema;
use serde::Deserialize;
use serde::Serialize;

fn print_miette(diagnostic: &dyn miette::Diagnostic) -> String {
    struct F<'a>(&'a dyn miette::Diagnostic);
    impl std::fmt::Display for F<'_> {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            miette::MietteHandlerOpts::new()
                .color(false)
                .build()
                .debug(self.0, f)
        }
    }

    F(diagnostic).to_string()
}

/// Subgraph level Automatic Persisted Queries (APQ) configuration
#[configuration]
struct ApqSubgraphConfig {
    /// Use APQs when querying this subgraph.
    #[allow(unused)]
    enabled: bool,
    /// Size of the in-memory cache.
    #[config(range(min = 0, max = 1024))]
    #[allow(unused)]
    cache_size: usize,
}

#[test]
fn incorrect_type_raises_error() {
    // Test that an incorrect YAML type gives a helpful error
    let err = parse_yaml::<ApqSubgraphConfig>("{ enabled: 1, cache_size: 1 }", &Default::default())
        .expect_err("should be error");
    insta::assert_snapshot!(print_miette(&err), @r#"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × 1 is not of type "boolean"
       ╭────
     1 │ { enabled: 1, cache_size: 1 }
       ·            ┬
       ·            ╰── 1 is not of type "boolean"
       ╰────
    "#);
}

/// A configuration type that's a number in the schema, but always fails to deserialize in
/// practice.
#[derive(Debug, Clone)]
struct Oops;

impl JsonSchema for Oops {
    fn schema_id() -> std::borrow::Cow<'static, str> {
        "oops".into()
    }
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Oops".into()
    }
    fn inline_schema() -> bool {
        true
    }
    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "number" })
    }
}

impl Validate for Oops {}

impl<'de> Deserialize<'de> for Oops {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = Oops;
            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                write!(formatter, "")
            }
            fn visit_u64<E>(self, _v: u64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Err(E::custom("always fails"))
            }
        }
        deserializer.deserialize_u64(Visitor)
    }
}

/// A value that is valid according to the schema, but cannot be deserialized.
#[configuration]
struct NonZeroConfig {
    #[config(default = Oops)]
    value: Oops,
}

/// A port below 1024, reported with the reporter's own diagnostic type.
#[derive(Debug, apollo_errors::Error, miette::Diagnostic)]
#[error("ports below 1024 are reserved")]
#[diagnostic(code(example::reserved_port))]
struct Reserved {
    #[label("reserved")]
    span: Option<miette::SourceSpan>,
}

#[configuration(validate = check_port)]
struct PortConfig {
    #[config(default = 80)]
    port: u16,
}

/// Every way a rule can report: at the root, at a nested value, and carrying its own label.
fn check_port(config: &PortConfig, mut errors: ErrorCollector<'_>) {
    if config.port < 1024 {
        errors.report_simple("the configuration is unusable");

        let mut port = errors.nest("port");
        port.report_simple("port must be 1024 or above");
        let span = port.span();
        port.report(Reserved { span });
    }
}

#[test]
fn correct_schema_type_but_not_deserializable() {
    let err = parse_yaml::<NonZeroConfig>("{ value: 0 }", &Default::default())
        .expect_err("should be error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::parse

      × failed to parse value: always fails
       ╭────
     1 │ { value: 0 }
       ·          ┬
       ·          ╰── this value could not be parsed
       ╰────
    ");
}

#[test]
fn nan_is_not_supported() {
    // Test that a value that's not representable in the Rust struct gives a helpful error
    let err =
        parse_yaml::<ApqSubgraphConfig>("{ enabled: true, cache_size: .nan }", &Default::default())
            .expect_err("should be error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::invalid_number

      × unsupported value
      ╰─▶ unsupported value
       ╭────
     1 │ { enabled: true, cache_size: .nan }
       ·                              ──┬─
       ·                                ╰── NaN/Infinity are not suported in configuration
       ╰────
    ");
}

#[test]
fn infinity_is_not_supported() {
    // Test that a value that's not representable in the Rust struct gives a helpful error
    let err =
        parse_yaml::<ApqSubgraphConfig>("{ enabled: true, cache_size: .inf }", &Default::default())
            .expect_err("should be error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::invalid_number

      × unsupported value
      ╰─▶ unsupported value
       ╭────
     1 │ { enabled: true, cache_size: .inf }
       ·                              ──┬─
       ·                                ╰── NaN/Infinity are not suported in configuration
       ╰────
    ");
}

#[test]
fn unrepresentable_value_raises_validation_error() {
    // Test that a value that's not representable in the Rust struct gives a helpful error
    let err =
        parse_yaml::<ApqSubgraphConfig>("{ enabled: true, cache_size: -1 }", &Default::default())
            .expect_err("should be error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × -1 is less than the minimum of 0
       ╭────
     1 │ { enabled: true, cache_size: -1 }
       ·                              ─┬
       ·                               ╰── -1 is less than the minimum of 0
       ╰────
    ");
}

#[test]
fn out_of_range_value_raises_validation_error() {
    // Test that a value that's not representable in the Rust struct gives a helpful error
    let err = parse_yaml::<ApqSubgraphConfig>(
        "{ enabled: true, cache_size: 12345 }",
        &Default::default(),
    )
    .expect_err("should be error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × 12345 is greater than the maximum of 1024
       ╭────
     1 │ { enabled: true, cache_size: 12345 }
       ·                              ──┬──
       ·                                ╰── 12345 is greater than the maximum of 1024
       ╰────
    ");
}

#[test]
fn additional_properties_not_allowed() {
    // Test that a value that's not representable in the Rust struct gives a helpful error
    let err = parse_yaml::<ApqSubgraphConfig>(
        "{ enabled: true, cache_size: 10, unknown: should_error }",
        &Default::default(),
    )
    .expect_err("should be error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × Additional properties are not allowed ('unknown' was unexpected)
       ╭────
     1 │ { enabled: true, cache_size: 10, unknown: should_error }
       ·                                  ───┬───
       ·                                     ╰── Additional properties are not allowed ('unknown' was unexpected)
       ╰────
    ");
}

#[test]
fn regex_patterns_are_enforced() {
    #[configuration]
    struct SampleConfig {
        #[config(pattern(r"^\d+$"))]
        #[allow(unused)]
        numeric_string: String,
    }

    parse_yaml::<SampleConfig>(r#"numeric_string: "20""#, &Default::default())
        .expect("should pass pattern");
    parse_yaml::<SampleConfig>(r#"numeric_string: "20a""#, &Default::default())
        .expect_err("should not pass pattern");
}

#[test]
fn custom_type_validation() {
    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    struct AlphanumericString(String);

    impl Validate for AlphanumericString {
        fn validate(&self, mut errors: ErrorCollector<'_>) {
            if !self.0.chars().all(|c| c.is_alphanumeric()) {
                errors.report_simple("must be alphanumeric");
            }
        }
    }

    #[configuration]
    struct Config {
        #[config(required)]
        alpha: AlphanumericString,
    }

    parse_yaml::<Config>("alpha: abcdef123", &Default::default()).expect("should be valid");

    let err = parse_yaml::<Config>("alpha: abcd!f123", &Default::default())
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × must be alphanumeric
       ╭────
     1 │ alpha: abcd!f123
       ·        ────┬────
       ·            ╰── must be alphanumeric
       ╰────
    ");
}

#[test]
fn custom_type_validation_traces_lists() {
    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    struct AlphanumericString(String);

    impl Validate for AlphanumericString {
        fn validate(&self, mut errors: ErrorCollector<'_>) {
            if !self.0.chars().all(|c| c.is_alphanumeric()) {
                errors.report_simple("must be alphanumeric");
            }
        }
    }

    #[configuration]
    struct Nested {
        alphas: Vec<AlphanumericString>,
    }

    #[configuration]
    struct Config {
        nested: Nested,
    }

    let err = parse_yaml::<Config>(
        r#"
nested:
  alphas:
    - valid
    - abcd!f123
    "#,
        &Default::default(),
    )
    .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × must be alphanumeric
       ╭─[5:7]
     4 │     - valid
     5 │     - abcd!f123
       ·       ────┬────
       ·           ╰── must be alphanumeric
     6 │     
       ╰────
    ");
}

#[test]
fn custom_tye_validation_through_overrides() {
    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    struct AlphanumericString(String);

    impl Validate for AlphanumericString {
        fn validate(&self, mut errors: ErrorCollector<'_>) {
            if !self.0.chars().all(|c| c.is_alphanumeric()) {
                errors.report_simple("must be alphanumeric");
            }
        }
    }

    #[configuration]
    struct Config {
        #[config(required)]
        alpha: Overridable<AlphanumericString>,
    }

    parse_yaml::<Config>(
        "
alpha:
    global: abcdef123
    overrides:
        key: abcdef456
    ",
        &Default::default(),
    )
    .expect("should be valid");

    let err = parse_yaml::<Config>(
        "
alpha:
    global: abcdef!123
    overrides:
        key: abcdef456
    ",
        &Default::default(),
    )
    .expect_err("should report a validation error in the global part");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × must be alphanumeric
       ╭─[3:13]
     2 │ alpha:
     3 │     global: abcdef!123
       ·             ─────┬────
       ·                  ╰── must be alphanumeric
     4 │     overrides:
       ╰────
    ");

    let err = parse_yaml::<Config>(
        "
alpha:
    global: abcdef123
    overrides:
        key: abcdef!456
    ",
        &Default::default(),
    )
    .expect_err("should report a validation error in the overrides part");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × must be alphanumeric
       ╭─[5:14]
     4 │     overrides:
     5 │         key: abcdef!456
       ·              ─────┬────
       ·                   ╰── must be alphanumeric
     6 │     
       ╰────
    ");
}

#[test]
fn cross_field_custom_validation() {
    #[configuration]
    #[derive(PartialEq, Eq)]
    struct Nested {
        a: usize,
        b: usize,
    }

    #[configuration(validate = validate_everything)]
    struct Config {
        nested: Nested,
        other_nested: Nested,
    }

    fn validate_everything(config: &Config, mut errors: ErrorCollector<'_>) {
        if config.nested == config.other_nested {
            let nested = errors.nest("nested").span();
            let other_nested = errors.nest("other_nested").span();
            let labels = [
                (nested, "one value specified here"),
                (other_nested, "other value specified here"),
            ]
            .into_iter()
            .filter_map(|(span, label)| Some(miette::LabeledSpan::at(span?, label)))
            .collect::<Vec<_>>();
            errors.report(miette::diagnostic!(
                code = "test::conflicting_nested",
                labels = labels,
                "`nested` and `other_nested` must not have the same values",
            ));
        }
    }

    let err = parse_yaml::<Config>(
        r#"
nested: { a: 1, b: 2 }
other_nested: { a: 1, b: 2 }
    "#,
        &Default::default(),
    )
    .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: test::conflicting_nested

      × `nested` and `other_nested` must not have the same values
       ╭─[2:9]
     1 │ 
     2 │ nested: { a: 1, b: 2 }
       ·         ──────┬──────
       ·               ╰── one value specified here
     3 │ other_nested: { a: 1, b: 2 }
       ·               ──────┬──────
       ·                     ╰── other value specified here
     4 │     
       ╰────
    ");
}

#[test]
fn structure_or_enum_validation_only_runs_with_valid_fields() {
    #[configuration(validate = validate_struct)]
    struct StructConfig {
        #[config(validate = always_errors)]
        erroring_field: usize,
    }

    #[configuration]
    struct ValidConfig {
        valid_field: usize,
    }

    #[configuration]
    struct InvalidConfig {
        #[config(validate = always_errors)]
        erroring_field: usize,
    }

    #[configuration(validate = validate_enum)]
    enum EnumConfig {
        #[config(default)]
        Valid(ValidConfig),
        Invalid(InvalidConfig),
    }

    #[configuration]
    struct Config {
        s: StructConfig,
        e: EnumConfig,
    }

    fn always_errors(_v: &usize, mut errors: ErrorCollector<'_>) {
        errors.report_simple("you're cooked");
    }

    fn validate_struct(_config: &StructConfig, _errors: ErrorCollector<'_>) {
        panic!("struct validator should not be called when field is invalid");
    }

    fn validate_enum(_config: &EnumConfig, _errors: ErrorCollector<'_>) {
        panic!("enum validator should not be called when field is invalid");
    }

    let err = parse_yaml::<Config>(
        r#"
s: { erroring_field: 0 }
e: { invalid: { erroring_field: 0 } }
    "#,
        &Default::default(),
    )
    .expect_err("should report a validation error");
    // Must produce validation errors for both `erroring_field`s,
    // but not for the yaml objects around them
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭─[2:22]
     1 │ 
     2 │ s: { erroring_field: 0 }
       ·                      ┬
       ·                      ╰── you're cooked
     3 │ e: { invalid: { erroring_field: 0 } }
       ╰────

    Error: apollo::configuration::validation

      × you're cooked
       ╭─[3:33]
     2 │ s: { erroring_field: 0 }
     3 │ e: { invalid: { erroring_field: 0 } }
       ·                                 ┬
       ·                                 ╰── you're cooked
     4 │     
       ╰────
    ");
}

#[test]
fn validate_enum_field() {
    #[configuration]
    enum EnumConfig {
        #[config(default)]
        Valid { valid_field: usize },
        Invalid {
            #[config(validate = always_errors)]
            erroring_field: usize,
        },
    }

    #[configuration]
    struct Config {
        e: EnumConfig,
    }

    fn always_errors(_v: &usize, mut errors: ErrorCollector<'_>) {
        errors.report_simple("you're cooked");
    }

    parse_yaml::<Config>(
        r#"
e: { valid: { valid_field: 0 } }
    "#,
        &Default::default(),
    )
    .expect("should parse and validate");

    let err = parse_yaml::<Config>(
        r#"
e: { invalid: { erroring_field: 0 } }
    "#,
        &Default::default(),
    )
    .expect_err("should report a validation error");
    // Must produce validation errors for both `erroring_field`s,
    // but not for the yaml objects around them
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭─[2:33]
     1 │ 
     2 │ e: { invalid: { erroring_field: 0 } }
       ·                                 ┬
       ·                                 ╰── you're cooked
     3 │     
       ╰────
    ");
}

/// A field the document leaves at its default never appears in it, so a rule reporting on that
/// field has nothing to point at. The label is dropped rather than pointing at the start of the
/// document.
#[test]
fn defaulted_field_reports_without_a_label() {
    let err = parse_yaml::<PortConfig>("{}", &Default::default()).expect_err("80 is below 1024");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × the configuration is unusable
       ╭────
     1 │ {}
       · ┬
       · ╰── the configuration is unusable
       ╰────

    Error: apollo::configuration::validation

      × port must be 1024 or above

    Error: example::reserved_port

      × ports below 1024 are reserved
    ");
}

/// A value built in code has no YAML to point into. Its failures render as plain messages,
/// whichever rule reported them.
#[test]
fn programmatic_validation_renders_without_a_snippet() {
    let errors =
        apollo_configuration::validate(PortConfig { port: 80 }).expect_err("80 is below 1024");
    insta::assert_snapshot!(print_miette(&errors), @"
    apollo::configuration::schema

      × schema validation error

    Error: apollo::configuration::validation

      × the configuration is unusable

    Error: apollo::configuration::validation

      × port must be 1024 or above

    Error: example::reserved_port

      × ports below 1024 are reserved
    ");
}

/// `validate` runs the custom rules only. Constraints that live in the JSON schema need an
/// instance to check. A Rust value cannot supply one, so a host that validates a value it built
/// itself gets less than `parse_yaml` gives it.
#[test]
fn validate_does_not_enforce_schema_constraints() {
    apollo_configuration::validate(ApqSubgraphConfig {
        enabled: true,
        cache_size: 2048,
    })
    .expect("schema constraints are only checked by parse_yaml");
}

/// A host that deserializes configuration through its own system hands the JSON value over and
/// gets everything `parse_yaml` checks, without a document behind it.
#[test]
fn parse_json_enforces_schema_constraints() {
    let err = apollo_configuration::parse_json::<ApqSubgraphConfig>(serde_json::json!({
        "enabled": true,
        "cache_size": 2048,
    }))
    .expect_err("2048 is out of range");

    insta::assert_snapshot!(print_miette(&err), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × 2048 is greater than the maximum of 1024
    ");
}

/// The custom rules still run on the JSON path, after the schema constraints pass.
#[test]
fn parse_json_runs_custom_rules() {
    let err = apollo_configuration::parse_json::<PortConfig>(serde_json::json!({ "port": 80 }))
        .expect_err("80 is below 1024");

    // The messages match `programmatic_validation_renders_without_a_snippet`; what this pins is
    // the `ConfigError` wrapper the JSON path adds, and that no snippet frame is drawn.
    insta::assert_snapshot!(print_miette(&err), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × the configuration is unusable

    Error: apollo::configuration::validation

      × port must be 1024 or above

    Error: example::reserved_port

      × ports below 1024 are reserved
    ");
}

/// An unknown field is rejected on the JSON path too.
#[test]
fn parse_json_rejects_unknown_fields() {
    let err = apollo_configuration::parse_json::<ApqSubgraphConfig>(serde_json::json!({
        "enabled": true,
        "unknown": "should_error",
    }))
    .expect_err("unknown is not a field");

    insta::assert_snapshot!(print_miette(&err), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × Additional properties are not allowed ('unknown' was unexpected)
    ");
}

/// A value the schema accepts but `Deserialize` rejects reports the parse failure as a message
/// alone, with no snippet of a document that does not exist.
#[test]
fn parse_json_reports_a_deserialize_failure() {
    let err = apollo_configuration::parse_json::<NonZeroConfig>(serde_json::json!({ "value": 0 }))
        .expect_err("Oops never deserializes");

    insta::assert_snapshot!(print_miette(&err), @"
    apollo::configuration::parse

      × failed to parse value: always fails
    ");
}

/// An absent configuration arrives as `null`, and parses to the same defaults an empty YAML
/// document gives.
#[test]
fn parse_json_treats_null_as_an_empty_object() {
    #[configuration]
    struct Defaulted {
        #[config(default = 8080)]
        port: u16,
    }

    let from_json = apollo_configuration::parse_json::<Defaulted>(serde_json::Value::Null)
        .expect("every field has a default");
    let from_yaml =
        parse_yaml::<Defaulted>("", &Default::default()).expect("every field has a default");

    assert_eq!(from_json.port, from_yaml.port);
    assert_eq!(from_json.port, 8080);
}

/// A null value still runs the custom rules, which see the defaults. The constraints in the schema
/// do not fire, because the value has no field for them to check.
#[test]
fn parse_json_checks_a_null_value_against_the_rules_only() {
    // `check_port` rejects the default port, so the rules ran on the value the defaults produced.
    apollo_configuration::parse_json::<PortConfig>(serde_json::Value::Null)
        .expect_err("the default port is below 1024");

    #[configuration]
    struct OutOfRange {
        #[config(range(min = 1, max = 10))]
        size: usize,
    }

    // `size` defaults to 0, below its own minimum: a constraint is checked against a value that is
    // present, and an absent field is taken at its default instead.
    let config = apollo_configuration::parse_json::<OutOfRange>(serde_json::Value::Null)
        .expect("an absent field is not range checked");
    assert_eq!(config.size, 0);

    apollo_configuration::parse_json::<OutOfRange>(serde_json::json!({ "size": 0 }))
        .expect_err("a present field is range checked");
}

/// `${env.…}` references are expanded on the document path only. A value handed to `parse_json`
/// is taken as it is, so a string that looks like a reference stays one.
#[test]
fn parse_json_does_not_expand_variables() {
    #[configuration]
    struct EndpointConfig {
        url: String,
    }

    let from_json = apollo_configuration::parse_json::<EndpointConfig>(
        serde_json::json!({ "url": "${env.ENDPOINT}" }),
    )
    .expect("the reference is just a string here");
    assert_eq!(from_json.url, "${env.ENDPOINT}");

    let variables = MapVariables(HashMap::from([(
        "ENDPOINT".to_string(),
        "https://example.com".to_string(),
    )]));
    let from_yaml = parse_yaml::<EndpointConfig>(
        "url: ${env.ENDPOINT}",
        &ParseYamlOptions::default().variables(variables),
    )
    .expect("ENDPOINT is provided");
    assert_eq!(from_yaml.url, "https://example.com");
}

/// A value that breaks nothing comes back deserialized.
#[test]
fn parse_json_returns_the_configuration() {
    let config = apollo_configuration::parse_json::<ApqSubgraphConfig>(serde_json::json!({
        "enabled": true,
        "cache_size": 512,
    }))
    .expect("512 is in range");

    assert!(config.enabled);
    assert_eq!(config.cache_size, 512);
}
