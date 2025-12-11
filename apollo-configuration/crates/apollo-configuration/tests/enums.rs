use apollo_configuration::configuration;
use apollo_configuration::parse_yaml;

#[test]
fn enum_tuple_variant_with_config_struct() {
    #[configuration]
    #[derive(PartialEq, Eq)]
    struct Inner {
        #[config(default = "hello".to_string())]
        name: String,
        #[config(default = 42)]
        value: i64,
    }

    #[configuration]
    #[derive(PartialEq, Eq)]
    enum Wrapper {
        #[config(default)]
        Wrapped(Inner),
        Empty,
    }

    // Default creates Wrapped(Inner::default()) with Inner's field defaults
    let default = Wrapper::default();
    assert_eq!(
        default,
        Wrapper::Wrapped(Inner {
            name: "hello".to_string(),
            value: 42,
        })
    );

    // Parse YAML - inner struct should use its own defaults for missing fields
    let parsed: Wrapper =
        parse_yaml(r#"wrapped: { name: "custom" }"#, &Default::default()).expect("should parse");
    assert_eq!(
        parsed,
        Wrapper::Wrapped(Inner {
            name: "custom".to_string(),
            value: 42,
        })
    );
}

#[test]
fn enum_default_unit_variant() {
    #[configuration]
    #[derive(PartialEq, Eq)]
    enum LogLevel {
        Debug,
        #[config(default)]
        Info,
        Warn,
        Error,
    }

    assert_eq!(LogLevel::default(), LogLevel::Info);
}

#[test]
fn enum_default_struct_variant() {
    #[configuration]
    #[derive(PartialEq, Eq)]
    enum Endpoint {
        #[config(default)]
        Http {
            #[config(default = "http://localhost:8080".to_string())]
            url: String,
            #[config(default = 30)]
            timeout: u64,
        },
        Grpc {
            host: String,
            port: u16,
        },
    }

    let default = Endpoint::default();
    assert_eq!(
        default,
        Endpoint::Http {
            url: "http://localhost:8080".to_string(),
            timeout: 30,
        }
    );
}

#[test]
fn enum_struct_variant_field_defaults_in_yaml() {
    #[configuration]
    #[derive(PartialEq, Eq)]
    enum Endpoint {
        #[config(default)]
        Http {
            #[config(default = "http://localhost".to_string())]
            url: String,
            #[config(default = 30)]
            timeout: u64,
        },
        Grpc {
            #[config(required)]
            host: String,
            #[config(default = 9090)]
            port: u16,
        },
    }

    #[configuration]
    #[derive(PartialEq, Eq)]
    struct Config {
        #[config(required)]
        endpoint: Endpoint,
    }

    // HTTP with defaults - only specify url
    let config: Config = parse_yaml(
        r#"endpoint: { http: { url: "http://example.com" } }"#,
        &Default::default(),
    )
    .expect("should parse");
    assert_eq!(
        config.endpoint,
        Endpoint::Http {
            url: "http://example.com".to_string(),
            timeout: 30,
        }
    );

    // GRPC with required host, default port
    let config: Config = parse_yaml(
        r#"endpoint: { grpc: { host: "localhost" } }"#,
        &Default::default(),
    )
    .expect("should parse");
    assert_eq!(
        config.endpoint,
        Endpoint::Grpc {
            host: "localhost".to_string(),
            port: 9090,
        }
    );

    // GRPC with explicit port
    let config: Config = parse_yaml(
        r#"endpoint: { grpc: { host: "localhost", port: 8080 } }"#,
        &Default::default(),
    )
    .expect("should parse");
    assert_eq!(
        config.endpoint,
        Endpoint::Grpc {
            host: "localhost".to_string(),
            port: 8080,
        }
    );
}

#[test]
fn enum_struct_variant_required_field_error() {
    // Note: Struct variant fields default by default (same as struct fields).
    // Required fields have no serde(default) attribute, so they must be provided.
    #[configuration]
    enum Auth {
        ApiKey {
            #[config(required)]
            key: String,
        },
        Token {
            _token: String,
        },
    }

    // Missing required field should fail at parse time
    let result: Result<Auth, _> = parse_yaml(r#"api_key: {}"#, &Default::default());
    assert!(
        result.is_err(),
        "should fail when required field is missing"
    );

    // Providing the required field should work
    let auth: Auth = parse_yaml(r#"api_key: { key: "secret" }"#, &Default::default())
        .expect("should parse with required field");
    match auth {
        Auth::ApiKey { key } => assert_eq!(key, "secret"),
        _ => panic!("expected ApiKey variant"),
    }
}

#[test]
fn enum_struct_variant_validation() {
    #[configuration]
    #[derive(PartialEq, Eq)]
    enum Auth {
        ApiKey {
            #[config(pattern("^[A-Za-z0-9_-]+$"))]
            key: String,
        },
    }

    // Valid key should parse
    let auth: Auth = parse_yaml(r#"api_key: { key: "valid-key_123" }"#, &Default::default())
        .expect("valid key should parse");
    assert_eq!(
        auth,
        Auth::ApiKey {
            key: "valid-key_123".to_string()
        }
    );

    // Invalid key (contains space) should fail validation
    let result: Result<Auth, _> =
        parse_yaml(r#"api_key: { key: "invalid key" }"#, &Default::default());
    assert!(
        result.is_err(),
        "invalid key should fail pattern validation"
    );
}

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
