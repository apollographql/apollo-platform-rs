use apollo_configuration::configuration;
use apollo_configuration::parse_yaml;

#[test]
fn enum_of_structs_gives_helpful_error() {
    #[configuration]
    struct Left {
        left: String,
    }
    #[configuration]
    struct Right {
        right: i64,
    }

    #[configuration]
    // XXX(@goto-bus-stop): taggedness should be an argument to `#[configuration]`
    #[serde(untagged)]
    enum LeftOrRight {
        Left(Left),
        // #[config(default)]
        Right(Right),
    }

    impl Default for LeftOrRight {
        fn default() -> Self {
            Self::Right(Default::default())
        }
    }

    #[configuration]
    struct Config {
        r#enum: LeftOrRight,
    }

    parse_yaml::<Config>(r#"enum: { left: s }"#, &Default::default()).expect("should succeed");
    parse_yaml::<Config>(r#"enum: { right: 1 }"#, &Default::default()).expect("should succeed");
    let err = parse_yaml::<Config>(r#"enum: { right: s }"#, &Default::default())
        .expect_err("should not succeed");
    todo!("{err:?}");
}
