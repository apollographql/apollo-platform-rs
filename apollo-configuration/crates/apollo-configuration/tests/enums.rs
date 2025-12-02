use apollo_configuration::configuration;
use apollo_configuration::parse_yaml;

#[test]
#[ignore = "the helpful error message is not yet implemented"]
fn enum_of_structs_gives_helpful_error() {
    #[configuration]
    #[derive(PartialEq, Eq)]
    struct Left {
        left: String,
    }
    #[configuration]
    #[derive(PartialEq, Eq)]
    struct Right {
        right: i64,
    }

    #[configuration]
    #[derive(PartialEq, Eq)]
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
    #[derive(PartialEq, Eq)]
    struct Config {
        r#enum: LeftOrRight,
    }

    assert_eq!(
        parse_yaml::<Config>(r#"enum: { left: s }"#, &Default::default()).expect("should succeed"),
        Config {
            r#enum: LeftOrRight::Left(Left {
                left: "s".to_string()
            },)
        },
    );
    assert_eq!(
        parse_yaml::<Config>(r#"enum: { right: 1 }"#, &Default::default()).expect("should succeed"),
        Config {
            r#enum: LeftOrRight::Right(Right { right: 1 },)
        },
    );
    let err = parse_yaml::<Config>(r#"enum: { right: s }"#, &Default::default())
        .expect_err("should not succeed");

    // TODO(@goto-bus-stop): The current error is _not good_:
    // > XYZ is not valid under any of the schemas listed in the 'anyOf' keyword
    // It should be made good and then this test can be enabled. In particular,
    // for the example schema, it should point out that the value of the `right`
    // property is of the wrong type.
    assert_eq!(err.to_string(), "");
}
