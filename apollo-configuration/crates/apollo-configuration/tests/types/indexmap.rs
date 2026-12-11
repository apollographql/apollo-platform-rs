use apollo_configuration::ConfigParser;
use apollo_configuration::ErrorCollector;
use apollo_configuration::Validate;
use apollo_configuration::configuration;
use apollo_configuration::types::Url;
use indexmap::IndexSet;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[configuration]
struct IndexSetConfig {
    #[config(required)]
    urls: IndexSet<Url>,
}

#[test]
fn indexset_parses_in_document_order() {
    let config: IndexSetConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"urls: ["https://b.example.com", "https://a.example.com"]"#)
        .unwrap();

    assert_eq!(
        config.urls.get_index(0).unwrap().as_str(),
        "https://b.example.com/"
    );
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
struct Alphanumeric(String);

impl Validate for Alphanumeric {
    fn validate(&self, mut errors: ErrorCollector<'_>) {
        if !self.0.chars().all(|c| c.is_alphanumeric()) {
            errors.report_simple("must be alphanumeric");
        }
    }
}

#[configuration]
struct AlphanumericConfig {
    #[config(required)]
    names: IndexSet<Alphanumeric>,
}

/// Check that a Validate error points the diagnostic at the right thing.
#[test]
fn indexset_validation_error() {
    let err = ConfigParser::<AlphanumericConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml("names: [abc, def, bad!, ghi]")
        .expect_err("should fail validation");

    // Duplicates are rejected by json schema so we actually never reach Validate!
    insta::assert_snapshot!(crate::common::print_miette(&err), @"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × must be alphanumeric
       ╭────
     1 │ names: [abc, def, bad!, ghi]
       ·                   ──┬─
       ·                     ╰── must be alphanumeric
       ╰────
    ");
}

/// Check that a Validate error _after_ duplicate entries doesn't cause the diagnostic to point at
/// the wrong thing.
#[test]
fn indexset_rejects_duplicates() {
    let err = ConfigParser::<AlphanumericConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml("names: [abc, abc, abc, bad!]")
        .expect_err("should fail validation");

    // Duplicates are rejected by json schema so we actually never reach Validate!
    insta::assert_snapshot!(crate::common::print_miette(&err), @r#"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × ["abc","abc","abc","bad!"] has non-unique elements
       ╭────
     1 │ names: [abc, abc, abc, bad!]
       ·        ──────────┬─────────
       ·                  ╰── ["abc","abc","abc","bad!"] has non-unique elements
       ╰────
    "#);
}
