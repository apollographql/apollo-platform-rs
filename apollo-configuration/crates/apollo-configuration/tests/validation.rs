use apollo_configuration::ConfigParser;
use apollo_configuration::ErrorCollector;
use apollo_configuration::Overridable;
use apollo_configuration::Validate;
use apollo_configuration::configuration;
use schemars::JsonSchema;
use serde::Deserialize;
use serde::Serialize;

mod common;
use common::print_miette;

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
    let err = ConfigParser::<ApqSubgraphConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml("{ enabled: 1, cache_size: 1 }")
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

#[test]
fn correct_schema_type_but_not_deserializable() {
    /// A configuration type that's a number in the schema,
    /// but always fails to deserialize in practice.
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

    // Test that a value that is valid according to the schema, but can't be deserialized gives a
    // helpful error
    #[configuration]
    struct NonZeroConfig {
        #[config(default = Oops)]
        value: Oops,
    }

    let err = ConfigParser::<NonZeroConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml("{ value: 0 }")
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
    let err = ConfigParser::<ApqSubgraphConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml("{ enabled: true, cache_size: .nan }")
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
    let err = ConfigParser::<ApqSubgraphConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml("{ enabled: true, cache_size: .inf }")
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
    let err = ConfigParser::<ApqSubgraphConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml("{ enabled: true, cache_size: -1 }")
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
    let err = ConfigParser::<ApqSubgraphConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml("{ enabled: true, cache_size: 12345 }")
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
    let err = ConfigParser::<ApqSubgraphConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml("{ enabled: true, cache_size: 10, unknown: should_error }")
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

    ConfigParser::<SampleConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"numeric_string: "20""#)
        .expect("should pass pattern");
    ConfigParser::<SampleConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"numeric_string: "20a""#)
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

    ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml("alpha: abcdef123")
        .expect("should be valid");

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml("alpha: abcd!f123")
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

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml(
            r#"
nested:
  alphas:
    - valid
    - abcd!f123
    "#,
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

    ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml(
            "
alpha:
    default: abcdef123
    overrides:
        key: abcdef456
    ",
        )
        .expect("should be valid");

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml(
            "
alpha:
    default: abcdef!123
    overrides:
        key: abcdef456
    ",
        )
        .expect_err("should report a validation error in the default part");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × must be alphanumeric
       ╭─[3:14]
     2 │ alpha:
     3 │     default: abcdef!123
       ·              ─────┬────
       ·                   ╰── must be alphanumeric
     4 │     overrides:
       ╰────
    ");

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml(
            "
alpha:
    default: abcdef123
    overrides:
        key: abcdef!456
    ",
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
            let labels: Vec<_> = [
                errors.nest("nested").label("one value specified here"),
                errors
                    .nest("other_nested")
                    .label("other value specified here"),
            ]
            .into_iter()
            .flatten()
            .collect();
            errors.report(miette::diagnostic!(
                code = "test::conflicting_nested",
                labels = labels,
                "`nested` and `other_nested` must not have the same values",
            ));
        }
    }

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml(
            r#"
nested: { a: 1, b: 2 }
other_nested: { a: 1, b: 2 }
    "#,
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

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml(
            r#"
s: { erroring_field: 0 }
e: { invalid: { erroring_field: 0 } }
    "#,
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

    ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml(
            r#"
e: { valid: { valid_field: 0 } }
    "#,
        )
        .expect("should parse and validate");

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml(
            r#"
e: { invalid: { erroring_field: 0 } }
    "#,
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

fn always_errors(_v: &usize, mut errors: ErrorCollector<'_>) {
    errors.report_simple("you're cooked");
}

#[test]
fn enum_field_names_fall_back_to_rename_all_fields() {
    #[configuration]
    #[serde(rename_all_fields = "camelCase")]
    enum Config {
        #[config(default)]
        Valid,
        Invalid {
            #[config(validate = always_errors)]
            erroring_field: usize,
        },
    }

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml("invalid: { erroringField: 0 }")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ invalid: { erroringField: 0 }
       ·                           ┬
       ·                           ╰── you're cooked
       ╰────
    ");
}

#[test]
fn serialize_only_variant_rule_uses_enum_field_names() {
    #[configuration]
    #[serde(rename_all_fields = "camelCase")]
    enum Config {
        #[config(default)]
        Valid,
        #[serde(rename_all(serialize = "UPPERCASE"))]
        Invalid {
            #[config(validate = always_errors)]
            erroring_field: usize,
        },
    }

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml("invalid: { erroringField: 0 }")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ invalid: { erroringField: 0 }
       ·                           ┬
       ·                           ╰── you're cooked
       ╰────
    ");
}

#[test]
fn field_rename_overrides_variant_and_enum_rules() {
    #[configuration]
    #[serde(rename_all_fields = "camelCase")]
    enum Config {
        #[config(default)]
        Valid,
        #[serde(rename_all = "kebab-case")]
        Invalid {
            #[serde(rename = "failure")]
            #[config(validate = always_errors)]
            erroring_field: usize,
        },
    }

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml("invalid: { failure: 0 }")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ invalid: { failure: 0 }
       ·                     ┬
       ·                     ╰── you're cooked
       ╰────
    ");
}

#[test]
fn acronym_variant_name_uses_serde_casing() {
    #[configuration]
    enum Config {
        #[config(default)]
        Valid,
        HTTPServer {
            #[config(validate = always_errors)]
            erroring_field: usize,
        },
    }

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml("h_t_t_p_server: { erroring_field: 0 }")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ h_t_t_p_server: { erroring_field: 0 }
       ·                                   ┬
       ·                                   ╰── you're cooked
       ╰────
    ");
}

#[test]
fn custom_field_validator_reports_the_renamed_value() {
    #[configuration]
    struct Config {
        #[serde(rename = "retryLimit")]
        #[config(validate = always_errors)]
        retry_limit: usize,
    }

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml("retryLimit: 0")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ retryLimit: 0
       ·             ┬
       ·             ╰── you're cooked
       ╰────
    ");
}

#[test]
fn custom_struct_validator_labels_renamed_fields() {
    #[configuration(validate = validate_limits)]
    #[serde(rename_all = "camelCase")]
    struct Config {
        min_limit: usize,
        max_limit: usize,
    }

    fn validate_limits(config: &Config, mut errors: ErrorCollector<'_>) {
        if config.min_limit > config.max_limit {
            let labels: Vec<_> = [
                errors.nest("minLimit").label("minimum specified here"),
                errors.nest("maxLimit").label("maximum specified here"),
            ]
            .into_iter()
            .flatten()
            .collect();
            errors.report(miette::diagnostic!(
                code = "test::conflicting_limits",
                labels = labels,
                "minimum must not exceed maximum",
            ));
        }
    }

    let yaml = indoc::indoc! {"
        minLimit: 10
        maxLimit: 5
    "};
    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml(yaml)
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: test::conflicting_limits

      × minimum must not exceed maximum
       ╭─[1:11]
     1 │ minLimit: 10
       ·           ─┬
       ·            ╰── minimum specified here
     2 │ maxLimit: 5
       ·           ┬
       ·           ╰── maximum specified here
       ╰────
    ");
}

#[test]
fn renamed_field_reports_the_renamed_key() {
    #[configuration]
    struct Nested {
        #[config(validate = always_errors)]
        timeout_secs: usize,
    }

    #[configuration]
    struct Config {
        #[serde(rename = "not_nested")]
        #[allow(unused)]
        nested: Nested,
    }

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml("not_nested: { timeout_secs: 1 }")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ not_nested: { timeout_secs: 1 }
       ·                             ┬
       ·                             ╰── you're cooked
       ╰────
    ");
}

#[test]
fn rename_all_container_reports_the_transformed_key() {
    #[configuration]
    struct Nested {
        #[config(validate = always_errors)]
        timeout_secs: usize,
    }

    #[configuration]
    #[serde(rename_all = "camelCase")]
    struct Config {
        #[allow(unused)]
        nested_thing: Nested,
    }

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml("nestedThing: { timeout_secs: 1 }")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ nestedThing: { timeout_secs: 1 }
       ·                              ┬
       ·                              ╰── you're cooked
       ╰────
    ");
}

#[test]
fn unconventional_field_name_reports_the_verbatim_key() {
    #[configuration]
    struct Nested {
        #[config(validate = always_errors)]
        timeout_secs: usize,
    }

    #[configuration]
    #[allow(non_snake_case)]
    struct Config {
        #[allow(unused)]
        maxAge: Nested,
    }

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml("maxAge: { timeout_secs: 1 }")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ maxAge: { timeout_secs: 1 }
       ·                         ┬
       ·                         ╰── you're cooked
       ╰────
    ");
}

#[test]
fn split_rename_reports_the_deserialize_key() {
    #[configuration]
    struct Nested {
        #[config(validate = always_errors)]
        timeout_secs: usize,
    }

    #[configuration]
    struct Config {
        #[serde(rename(deserialize = "read_as", serialize = "written_as"))]
        #[allow(unused)]
        nested: Nested,
    }

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml("read_as: { timeout_secs: 1 }")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ read_as: { timeout_secs: 1 }
       ·                          ┬
       ·                          ╰── you're cooked
       ╰────
    ");
}

#[test]
fn renamed_enum_variant_reports_the_renamed_key() {
    #[configuration]
    enum EnumConfig {
        #[config(default)]
        Valid { valid_field: usize },
        #[serde(rename = "not_invalid")]
        Invalid {
            #[config(validate = always_errors)]
            erroring_field: usize,
        },
    }

    #[configuration]
    struct Config {
        #[allow(unused)]
        e: EnumConfig,
    }

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml("e: { not_invalid: { erroring_field: 0 } }")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ e: { not_invalid: { erroring_field: 0 } }
       ·                                     ┬
       ·                                     ╰── you're cooked
       ╰────
    ");
}

#[test]
fn renamed_enum_variant_field_reports_the_renamed_key() {
    #[configuration]
    enum EnumConfig {
        #[config(default)]
        Valid { valid_field: usize },
        Invalid {
            #[serde(rename = "not_erroring_field")]
            #[config(validate = always_errors)]
            erroring_field: usize,
        },
    }

    #[configuration]
    struct Config {
        #[allow(unused)]
        e: EnumConfig,
    }

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml("e: { invalid: { not_erroring_field: 0 } }")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ e: { invalid: { not_erroring_field: 0 } }
       ·                                     ┬
       ·                                     ╰── you're cooked
       ╰────
    ");
}

#[test]
fn variant_rename_all_overrides_enum_rename_all_fields() {
    #[configuration]
    #[serde(rename_all_fields = "camelCase")]
    enum EnumConfig {
        #[config(default)]
        Valid,
        #[serde(rename_all(deserialize = "snake_case", serialize = "UPPERCASE"))]
        Invalid {
            #[config(validate = always_errors)]
            erroring_field: usize,
        },
    }

    #[configuration]
    struct Config {
        e: EnumConfig,
    }

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml("e: { invalid: { erroring_field: 0 } }")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ e: { invalid: { erroring_field: 0 } }
       ·                                 ┬
       ·                                 ╰── you're cooked
       ╰────
    ");
}

#[test]
fn flattened_field_reports_the_parent_key() {
    #[configuration]
    struct Inner {
        #[config(validate = always_errors)]
        erroring_field: usize,
    }

    #[configuration]
    struct Config {
        #[serde(flatten)]
        #[config(required)]
        #[allow(unused)]
        inner: Inner,
    }

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml("{ erroring_field: 0 }")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ { erroring_field: 0 }
       ·                   ┬
       ·                   ╰── you're cooked
       ╰────
    ");
}

#[test]
fn untagged_variants_report_their_value_location() {
    #[configuration]
    struct Inner {
        #[config(validate = always_errors)]
        erroring_field: usize,
    }

    #[configuration]
    #[serde(untagged)]
    enum Untagged {
        Newtype(Inner),
        Tuple(usize, Inner),
        Named {
            #[config(validate = always_errors)]
            named_field: usize,
        },
    }

    #[configuration]
    enum Config {
        Tagged(Inner),
        #[serde(untagged)]
        Untagged(Untagged),
    }

    let parser = ConfigParser::<Config>::builder().build().unwrap();

    let err = parser
        .parse_yaml("tagged: { erroring_field: 17 }")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ tagged: { erroring_field: 17 }
       ·                           ─┬
       ·                            ╰── you're cooked
       ╰────
    ");

    let err = parser
        .parse_yaml("{ erroring_field: 17 }")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ { erroring_field: 17 }
       ·                   ─┬
       ·                    ╰── you're cooked
       ╰────
    ");

    let err = parser
        .parse_yaml("[1, { erroring_field: 17 }]")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ [1, { erroring_field: 17 }]
       ·                       ─┬
       ·                        ╰── you're cooked
       ╰────
    ");

    let err = parser
        .parse_yaml("{ named_field: 17 }")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ { named_field: 17 }
       ·                ─┬
       ·                 ╰── you're cooked
       ╰────
    ");
}

#[test]
fn flattened_variant_field_reports_the_variant_key() {
    #[configuration]
    struct Inner {
        #[config(validate = always_errors)]
        erroring_field: usize,
    }

    #[configuration]
    enum Config {
        #[config(default)]
        Valid,
        Invalid {
            #[serde(flatten)]
            #[allow(unused)]
            inner: Inner,
        },
    }

    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml("invalid: { erroring_field: 0 }")
        .expect_err("should report a validation error");
    insta::assert_snapshot!(print_miette(&err), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × you're cooked
       ╭────
     1 │ invalid: { erroring_field: 0 }
       ·                            ┬
       ·                            ╰── you're cooked
       ╰────
    ");
}
