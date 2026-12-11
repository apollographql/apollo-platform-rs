use apollo_configuration::ConfigParser;
use apollo_configuration::configuration;
use apollo_configuration::types::Url;

#[configuration]
struct ArrayConfig {
    #[config(required)]
    urls: [Url; 2],
}

#[test]
fn array_parses() {
    let config: ArrayConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"urls: ["https://a.example.com", "https://b.example.com"]"#)
        .unwrap();

    assert_eq!(config.urls[1].as_str(), "https://b.example.com/");
}

#[test]
fn array_with_wrong_length_is_rejected() {
    let result = ConfigParser::<ArrayConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"urls: ["https://a.example.com"]"#);

    let err = result.expect_err("one element is too few");
    insta::assert_snapshot!(crate::common::print_miette(&err), @r#"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × ["https://a.example.com"] has less than 2 items
       ╭────
     1 │ urls: ["https://a.example.com"]
       ·       ────────────┬───────────
       ·                   ╰── ["https://a.example.com"] has less than 2 items
       ╰────
    "#);
}
