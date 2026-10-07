use apollo_configuration::ConfigParser;
use apollo_configuration::configuration;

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

    let default = Wrapper::default();
    assert_eq!(
        default,
        Wrapper::Wrapped(Inner {
            name: "hello".to_string(),
            value: 42,
        })
    );

    let parsed: Wrapper = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"wrapped: { name: "custom" }"#)
        .expect("should parse");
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
fn enum_unit_variant_parses_from_yaml() {
    #[configuration]
    #[derive(PartialEq, Eq)]
    enum LogLevel {
        Debug,
        #[config(default)]
        Info,
        Warn,
        Error,
    }

    #[configuration]
    #[derive(PartialEq, Eq)]
    struct Config {
        log_level: LogLevel,
    }

    let config: Config = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"log_level: debug"#)
        .expect("should parse");
    assert_eq!(config.log_level, LogLevel::Debug);

    let config: Config = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"log_level: warn"#)
        .expect("should parse");
    assert_eq!(config.log_level, LogLevel::Warn);

    let config: Config = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"{}"#)
        .expect("should parse");
    assert_eq!(config.log_level, LogLevel::Info);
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

    let config: Config = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"endpoint: { http: { url: "http://example.com" } }"#)
        .expect("should parse");
    assert_eq!(
        config.endpoint,
        Endpoint::Http {
            url: "http://example.com".to_string(),
            timeout: 30,
        }
    );

    let config: Config = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"endpoint: { grpc: { host: "localhost" } }"#)
        .expect("should parse");
    assert_eq!(
        config.endpoint,
        Endpoint::Grpc {
            host: "localhost".to_string(),
            port: 9090,
        }
    );

    let config: Config = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"endpoint: { grpc: { host: "localhost", port: 8080 } }"#)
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

    let result: Result<Auth, _> = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"api_key: {}"#);
    assert!(result.is_err(), "missing required field `key` should fail");

    let auth: Auth = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"api_key: { key: "secret" }"#)
        .expect("should parse");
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

    let auth: Auth = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"api_key: { key: "valid-key_123" }"#)
        .expect("should parse");
    assert_eq!(
        auth,
        Auth::ApiKey {
            key: "valid-key_123".to_string()
        }
    );

    let result: Result<Auth, _> = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"api_key: { key: "invalid key" }"#);
    assert!(
        result.is_err(),
        "key with spaces should fail pattern validation"
    );
}

#[test]
fn enum_with_cfg_gated_variants() {
    #[configuration]
    #[derive(PartialEq, Eq)]
    enum Exporter {
        #[config(default)]
        Stdout,
        // cfg(test) is always true during tests
        #[cfg(test)]
        Enabled { endpoint: String },
        // cfg(not(test)) is always false during tests
        #[cfg(not(test))]
        Disabled { endpoint: String },
    }

    assert_eq!(Exporter::default(), Exporter::Stdout);

    // Enabled variant is available
    let exporter: Exporter = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"enabled: { endpoint: "http://localhost:4317" }"#)
        .expect("should parse cfg-enabled variant");
    assert_eq!(
        exporter,
        Exporter::Enabled {
            endpoint: "http://localhost:4317".to_string()
        }
    );

    // Disabled variant should fail (unknown variant)
    let result: Result<Exporter, _> = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"disabled: { endpoint: "http://localhost" }"#);
    assert!(
        result.is_err(),
        "cfg-disabled variant should not be accepted"
    );
}

#[test]
fn enum_struct_variant_with_cfg_gated_fields() {
    #[configuration]
    #[derive(PartialEq, Eq)]
    enum Endpoint {
        #[config(default)]
        Http {
            #[config(default = "http://localhost".to_string())]
            url: String,
            // cfg(test) is always true during tests
            #[cfg(test)]
            #[config(default = 30)]
            enabled_timeout: u64,
            // cfg(not(test)) is always false during tests
            #[cfg(not(test))]
            #[config(default = 60)]
            disabled_timeout: u64,
        },
    }

    // Default includes enabled field, excludes disabled field
    let default = Endpoint::default();
    assert_eq!(
        default,
        Endpoint::Http {
            url: "http://localhost".to_string(),
            enabled_timeout: 30,
        }
    );

    // Parsing works with enabled field
    let endpoint: Endpoint = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"http: { url: "http://example.com", enabled_timeout: 60 }"#)
        .expect("should parse");
    assert_eq!(
        endpoint,
        Endpoint::Http {
            url: "http://example.com".to_string(),
            enabled_timeout: 60,
        }
    );

    // Disabled field should fail (unknown field)
    let result: Result<Endpoint, _> = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"http: { url: "http://example.com", disabled_timeout: 60 }"#);
    assert!(result.is_err(), "cfg-disabled field should not be accepted");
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
        ConfigParser::<Config>::builder()
            .build()
            .unwrap()
            .parse_yaml(r#"enum: { left: s }"#)
            .expect("should succeed"),
        Config {
            r#enum: LeftOrRight::Left(Left {
                left: "s".to_string()
            },)
        },
    );
    assert_eq!(
        ConfigParser::<Config>::builder()
            .build()
            .unwrap()
            .parse_yaml(r#"enum: { right: 1 }"#)
            .expect("should succeed"),
        Config {
            r#enum: LeftOrRight::Right(Right { right: 1 },)
        },
    );
    let err = ConfigParser::<Config>::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"enum: { right: s }"#)
        .expect_err("should not succeed");

    // TODO(@goto-bus-stop): The current error is _not good_:
    // > XYZ is not valid under any of the schemas listed in the 'anyOf' keyword
    // It should be made good and then this test can be enabled. In particular,
    // for the example schema, it should point out that the value of the `right`
    // property is of the wrong type.
    assert_eq!(err.to_string(), "");
}
