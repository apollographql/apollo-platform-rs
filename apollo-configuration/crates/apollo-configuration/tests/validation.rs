use apollo_configuration::configuration;
use apollo_configuration::parse_yaml;
use miette::EyreContext as _;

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
fn nan_is_not_supported() {
    // Test that a value that's not representable in the Rust struct gives a helpful error
    let err =
        parse_yaml::<ApqSubgraphConfig>("{ enabled: true, cache_size: .nan }", &Default::default())
            .expect_err("should be error");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::invalid_number

      × unsupported value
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
      × schema validation error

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
      × schema validation error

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
      × schema validation error

    Error: apollo::configuration::validation

      × Additional properties are not allowed ('unknown' was unexpected)
       ╭────
     1 │ { enabled: true, cache_size: 10, unknown: should_error }
       · ▲
       · ╰── Additional properties are not allowed ('unknown' was unexpected)
       ╰────
    ");
}

#[test]
fn regex_patterns() {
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
