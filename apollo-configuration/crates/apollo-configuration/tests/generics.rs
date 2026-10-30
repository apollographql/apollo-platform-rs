use apollo_configuration::ConfigParser;
use apollo_configuration::Configuration;
use apollo_configuration::ErrorCollector;
use apollo_configuration::configuration;
use apollo_configuration::export_json_schema;
use indoc::indoc;

mod common;
use common::print_miette;

/// Cache settings.
#[configuration]
struct CacheConfig<const DEFAULT_LIMIT: u64> {
    /// Maximum number of entries to keep.
    #[config(default = DEFAULT_LIMIT, validate = check_limit::<DEFAULT_LIMIT>)]
    limit: u64,
}

fn check_limit<const DEFAULT_LIMIT: u64>(limit: &u64, mut errors: ErrorCollector<'_>) {
    if *limit == 0 {
        errors.report_simple(format!(
            "limit must be at least 1 (default is {DEFAULT_LIMIT})"
        ));
    }
}

#[configuration]
struct Caches {
    parse: CacheConfig<512>,
    plan: CacheConfig<128>,
}

#[configuration]
struct MultipleDefaultsConfig<const MAX: u64> {
    #[config(default = MAX)]
    max: u64,
    #[config(default = 10)]
    min: u64,
}

fn parse_yaml<T: Configuration>(yaml: &str) -> Result<T, apollo_configuration::ConfigError> {
    ConfigParser::builder().build()?.parse_yaml(yaml)
}

#[test]
fn const_generic_as_default() {
    let caches = parse_yaml::<Caches>("").unwrap();
    assert_eq!(caches.parse.limit, 512);
    assert_eq!(caches.plan.limit, 128);

    let caches = Caches::default();
    assert_eq!(caches.parse.limit, 512);
    assert_eq!(caches.plan.limit, 128);
}

/// Tests that the generated functions for `min` that _do not_ use the const generic
/// compile despite the unused parameter.
#[test]
fn const_generic_and_literal_as_default() {
    let config = MultipleDefaultsConfig::<50>::default();
    assert_eq!(config.max, 50);
    assert_eq!(config.min, 10);
}

#[test]
fn const_generic_as_default_in_schema() {
    insta::assert_json_snapshot!(export_json_schema::<Caches>());
}

#[test]
fn const_generic_in_validation() {
    let err = parse_yaml::<Caches>(indoc! {"
        plan:
          limit: 0
    "})
    .expect_err("a zero limit should be rejected");

    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × limit must be at least 1 (default is 128)
       ╭─[2:10]
     1 │ plan:
     2 │   limit: 0
       ·          ┬
       ·          ╰── limit must be at least 1 (default is 128)
       ╰────
    ");
}

#[configuration]
enum Mode<const N: u64> {
    Left {
        #[config(default = N)]
        size: u64,
    },
    Right {
        size: u64,
    },
}

#[test]
fn const_generic_as_default_in_enum() {
    let mode = parse_yaml::<Mode<7>>("left: {}").unwrap();
    assert!(matches!(mode, Mode::Left { size: 7 }));

    let mode = parse_yaml::<Mode<7>>("right: {}").unwrap();
    assert!(matches!(mode, Mode::Right { size: 0 }));
}
