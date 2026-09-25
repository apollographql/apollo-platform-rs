//! Provides origin-based configuration for CORS.

use apollo_configuration::ErrorCollector;
use apollo_configuration::configuration;
use apollo_errors::miette;
use regex::Regex;
use std::time::Duration;

use crate::types::HeaderName;
use crate::types::ListOrAny;
use crate::types::Method;
use crate::types::Origin;

/// Configuration for a specific set of origins.
#[configuration(validate = validate_policy)]
pub struct PolicyConfig {
    /// The origins to allow requests from.
    ///
    /// Use the wildcard value "*" to allow all origins. Note due to YAML syntax restrictions, you
    /// must quote the value.
    pub allow_origins: ListOrAny<Origin>,

    /// Regex patterns to match origins against.
    ///
    /// The special Origin value `null` is excluded from `match_origins`, so it can never be
    /// matched. This value should normally not be used, [per MDN][origin-null]. If you do
    /// want to allow `null`, make sure you know what you're doing, and specify it in the
    /// `allow_origins` configuration as `allow_origins: ["null"]`.
    ///
    /// [origin-null]: https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Access-Control-Allow-Origin#null
    #[serde(with = "serde_regex")]
    #[schemars(with = "Vec<String>")]
    #[config(skip_validate)]
    pub match_origins: Vec<Regex>,

    /// Allowed request methods for these origins. By default, GET, POST, and OPTIONS are allowed.
    ///
    /// Use the wildcard value "*" to allow all methods. Note due to YAML syntax restrictions, you
    /// must quote the value.
    #[config(default = default_cors_methods())]
    pub allow_methods: ListOrAny<Method>,

    /// The request headers to allow.
    ///
    /// Use the wildcard value "*" to allow all headers. Note due to YAML syntax restrictions, you
    /// must quote the value.
    // XXX(@goto-bus-stop): The above default seems too permissive -- let's make sure we think through
    // the implications of that
    // XXX(@goto-bus-stop): Router has this additional documentation.
    // Should we work that into these docs?
    //
    // Note that if you set headers here,
    // you also want to have a look at your `CSRF` plugins configuration,
    // and make sure you either:
    // - accept `x-apollo-operation-name` AND / OR `apollo-require-preflight`
    // - defined `csrf` required headers in your yml configuration, as shown in the
    //   `examples/cors-and-csrf/custom-headers.router.yaml` files.
    pub allow_headers: ListOrAny<HeaderName>,

    /// Which response headers should be made available to scripts running in the browser
    /// in response to a cross-origin request.
    ///
    /// Use the wildcard value "*" to expose all headers. Note due to YAML syntax restrictions, you
    /// must quote the value.
    pub expose_headers: ListOrAny<HeaderName>,

    /// Specify the duration that the browser can cache the response for a preflight request as
    /// identified by the resource, the HTTP method, and the origin. If not set, every single
    /// cross-origin request will require a preflight request.
    #[serde(deserialize_with = "humantime_serde::deserialize")]
    #[schemars(with = "String")]
    #[config(skip_validate)]
    pub max_age: Option<Duration>,

    /// Set to true to add the `Access-Control-Allow-Credentials` header for these origins
    pub allow_credentials: bool,

    /// When `Some`, the `Access-Control-Allow-Private-Network` header will be added as well as the
    /// respective headers contained within the policy.
    pub private_network_access: Option<PrivateNetworkAccessPolicyConfig>,
}

/// Configuration to allow cross-origin access to a service running on a private network.
#[configuration]
pub struct PrivateNetworkAccessPolicyConfig {
    /// When specified, the `Private-Network-Access-ID` header will be added with the given ID.
    /// The ID must be a 48-bit value presented as 6 hexadecimal bytes separated by colons, e.g.
    /// `01:23:45:67:89:0A`.
    #[config(validate = validate_pna_id)]
    pub access_id: Option<String>,

    /// When `Some`, the `Private-Network-Access-Name` header will be added with the given name.
    /// The name can be at most 248 UTF-8 code units and match a RegEx equivalent to the ECMAScript
    /// RegEx `/^[a-z0-9_-.]+$/.`
    #[config(validate = validate_pna_name)]
    pub access_name: Option<String>,
}

fn validate_pna_id(opt: &Option<String>, mut errors: ErrorCollector<'_>) {
    let Some(access_id) = opt else { return };
    if access_id.len() != 17
        || access_id
            .split(':')
            .any(|s| s.len() != 2 || s.chars().any(|c| !c.is_ascii_hexdigit()))
    {
        let span = errors.span();
        errors.report(CorsConfigError::InvalidPrivateNetworkAccessId { label: span });
    }
}

fn validate_pna_name(opt: &Option<String>, mut errors: ErrorCollector<'_>) {
    let Some(access_name) = opt else { return };
    if access_name.is_empty() {
        let span = errors.span();
        errors.report(CorsConfigError::EmptyPrivateNetworkAccessName { label: span });
    }
    // NOTE: Simply checking the number of bytes in the string will suffice
    // (rather than chars) since all chars in the name are only a byte wide.
    else if access_name.len() > 248 {
        let span = errors.span();
        errors.report(CorsConfigError::LengthyPrivateNetworkAccessName { label: span });
    }
    // The access name needs to make the EMCAscript ReGex: `/^[a-z0-9_-.]+$/.`
    else if access_name
        .chars()
        .any(|c| !matches!(c, 'a'..='z' | '0'..='9' | '_' | '-' | '.'))
    {
        let span = errors.span();
        errors.report(CorsConfigError::InvalidPrivateNetworkAccessName { label: span });
    }
}

fn validate_policy(policy: &PolicyConfig, mut errors: ErrorCollector<'_>) {
    if policy.allow_credentials {
        if policy.allow_origins.is_any() {
            let error = CorsConfigError::AllowCredentialsWithWildcard {
                credentials: errors.nest("allow_credentials").span(),
                conflict: errors.nest("allow_origins").span(),
            };
            errors.report_at(["allow_credentials", "allow_origins"], error);
        }

        if policy.allow_headers.is_any() {
            let error = CorsConfigError::AllowCredentialsWithWildcard {
                credentials: errors.nest("allow_credentials").span(),
                conflict: errors.nest("allow_headers").span(),
            };
            errors.report_at(["allow_credentials", "allow_headers"], error);
        }

        if policy.allow_methods.is_any() {
            let error = CorsConfigError::AllowCredentialsWithWildcard {
                credentials: errors.nest("allow_credentials").span(),
                conflict: errors.nest("allow_methods").span(),
            };
            errors.report_at(["allow_credentials", "allow_methods"], error);
        }

        if policy.expose_headers.is_any() {
            let error = CorsConfigError::AllowCredentialsWithWildcard {
                credentials: errors.nest("allow_credentials").span(),
                conflict: errors.nest("expose_headers").span(),
            };
            errors.report_at(["allow_credentials", "expose_headers"], error);
        }
    }
}

fn default_cors_methods() -> ListOrAny<Method> {
    vec![
        Method::from(http::Method::GET),
        Method::from(http::Method::POST),
        Method::from(http::Method::OPTIONS),
    ]
    .into()
}

/// Cross origin request configuration.
#[configuration]
pub struct CorsConfig {
    /// CORS configurations for different origins. Policies are matched against request origins
    /// in order, first looking for an exact match, then for regex matches.
    ///
    /// By default, no policies are configured, and thus _no_ cross-origin requests are allowed.
    pub policies: Vec<PolicyConfig>,
}

#[derive(Debug, apollo_errors::Error, miette::Diagnostic, PartialEq, Eq)]
pub(crate) enum CorsConfigError {
    #[error("invalid origin")]
    #[diagnostic(
        code(cors::config::trailing_slash),
        help("a serialized origin has no trailing slash")
    )]
    TrailingSlashInOrigin {
        #[label("origin must not have a trailing slash")]
        label: Option<miette::SourceSpan>,
    },
    #[error("Cannot combine `Access-Control-Allow-Credentials: true` with a wildcard allowlist")]
    #[diagnostic(code(cors::config::illegal_allow_credentials))]
    AllowCredentialsWithWildcard {
        #[label("Access-Control-Allow-Credentials enabled here")]
        credentials: Option<miette::SourceSpan>,
        #[label("conflicting wildcard configured here")]
        conflict: Option<miette::SourceSpan>,
    },
    #[error(r#"Origin could not be parsed as a header value."#)]
    #[diagnostic(code(cors::config::allow_origins))]
    InvalidOrigin {
        #[label("not a valid header value")]
        label: Option<miette::SourceSpan>,
    },
    #[error(r#"wildcard "*" value not allowed in a list"#)]
    #[diagnostic(
        code(cors::config::wildcard),
        help(r#"replace the list by the single string value "*""#)
    )]
    WildcardInList {
        #[label("wildcard value not allowed")]
        label: Option<miette::SourceSpan>,
    },
    #[error("`Private-Network-Access-Name` header value must not be empty.")]
    #[diagnostic(code(cors::config::pna_name))]
    EmptyPrivateNetworkAccessName {
        #[label("must not be empty")]
        label: Option<miette::SourceSpan>,
    },
    #[error("`Private-Network-Access-Name` header value must be no longer than 248 characters.")]
    #[diagnostic(code(cors::config::pna_name))]
    LengthyPrivateNetworkAccessName {
        #[label("name is too long")]
        label: Option<miette::SourceSpan>,
    },
    #[error("`Private-Network-Access-Name` header value can only contain the characters a-z0-9_-.")]
    #[diagnostic(code(cors::config::pna_name))]
    InvalidPrivateNetworkAccessName {
        #[label("invalid access name")]
        label: Option<miette::SourceSpan>,
    },
    #[error(
        "`Private-Network-Access-ID` header value must be a 48-bit value presented as 6 hexadecimal bytes separated by colons"
    )]
    #[diagnostic(code(cors::config::pna_id))]
    InvalidPrivateNetworkAccessId {
        #[label("invalid access ID")]
        label: Option<miette::SourceSpan>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_configuration::Configuration;
    use apollo_errors::miette::EyreContext as _;

    fn parse_with_diagnostic<T: Configuration>(yaml: &str) -> Result<T, String> {
        let result = apollo_configuration::ConfigParser::<T>::builder()
            .build()
            .unwrap()
            .parse_yaml(yaml);
        result.map_err(|err| {
            struct F<'a>(&'a dyn miette::Diagnostic);
            impl std::fmt::Display for F<'_> {
                fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    miette::MietteHandlerOpts::new()
                        .terminal_links(false)
                        .color(false)
                        .width(160)
                        .build()
                        .debug(self.0, f)
                }
            }

            F(&err).to_string()
        })
    }

    macro_rules! assert_diagnostic {
        ( $ty:ty, $input:literal, @$result:literal ) => {
            let err = parse_with_diagnostic::<$ty>(indoc::indoc!($input)).expect_err("should not parse");
            insta::assert_snapshot!(err, @$result);
        }
    }

    #[test]
    fn test_json_schema() {
        insta::assert_json_snapshot!(apollo_configuration::export_json_schema::<CorsConfig>());
    }

    #[test]
    fn deserialize_origin() {
        #[configuration]
        struct OriginConfig {
            allow_origins: ListOrAny<Origin>,
        }

        let config: OriginConfig = apollo_configuration::ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
        allow_origins: "*"
    "#,
            )
            .expect("should parse");

        assert!(config.allow_origins.is_any());

        let config: OriginConfig = apollo_configuration::ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
        allow_origins:
          - https://studio.apollographql.com
    "#,
            )
            .expect("should parse");

        let ListOrAny::Allowlist(list) = config.allow_origins else {
            panic!("allow_origins should be a list");
        };
        assert_eq!(list, vec![Origin::from("https://studio.apollographql.com")]);

        assert_diagnostic!(OriginConfig, r#"
        allow_origins:
          - "*"
        "#, @r#"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::wildcard

          × wildcard "*" value not allowed in a list
           ╭─[2:5]
         1 │ allow_origins:
         2 │   - "*"
           ·     ─┬─
           ·      ╰── wildcard value not allowed
           ╰────
          help: replace the list by the single string value "*"
        "#);

        assert_diagnostic!(OriginConfig, r#"
        allow_origins:
          - https://studio.apollographql.com/
        "#, @r"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::trailing_slash

          × invalid origin
           ╭─[2:5]
         1 │ allow_origins:
         2 │   - https://studio.apollographql.com/
           ·     ────────────────┬────────────────
           ·                     ╰── origin must not have a trailing slash
           ╰────
          help: a serialized origin has no trailing slash
        ");
    }

    #[test]
    fn test_valid_allow_headers_cors_configuration() {
        let result = apollo_configuration::ConfigParser::<CorsConfig>::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
        policies:
          - allow_headers:
            - good-name
        "#,
            );
        assert!(result.is_ok());
    }

    #[test]
    fn test_bad_allow_headers_cors_configuration() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
          - allow_headers:
            - "bad\nname"
        "#, @r#"
        apollo::configuration::parse

          × failed to parse value: invalid HTTP header name
           ╭─[3:7]
         2 │   - allow_headers:
         3 │     - "bad\nname"
           ·       ─────┬─────
           ·            ╰── this value could not be parsed
           ╰────
        "#);
    }

    #[test]
    fn test_valid_allow_methods_validation() {
        // Valid methods
        let _cors = apollo_configuration::ConfigParser::<CorsConfig>::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
        policies:
          - allow_methods: [PUT, DELETE]
        "#,
            )
            .expect("should be valid");
    }

    #[test]
    fn test_bad_allow_methods_cors_configuration() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
          - allow_methods:
            - "bad\nname"
        "#, @r#"
        apollo::configuration::parse

          × failed to parse value: invalid HTTP method
           ╭─[3:7]
         2 │   - allow_methods:
         3 │     - "bad\nname"
           ·       ─────┬─────
           ·            ╰── this value could not be parsed
           ╰────
        "#);
    }

    #[test]
    fn test_bad_origins_cors_configuration() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
          - allow_origins:
            - "bad\norigin"
        "#, @r#"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::allow_origins

          × Origin could not be parsed as a header value.
           ╭─[3:7]
         2 │   - allow_origins:
         3 │     - "bad\norigin"
           ·       ──────┬──────
           ·             ╰── not a valid header value
           ╰────
        "#);
    }

    #[test]
    fn test_bad_match_origins_cors_configuration() {
        // TODO(@goto-bus-stop): Point to the actual string,
        // this currently does not happen because it is a `serde` deserialization error and not a
        // validation error.
        assert_diagnostic!(CorsConfig, r#"
        policies:
          - allow_origins: ["https://studio.apollographql.com"]
            match_origins: ["["]
            allow_credentials: false
            allow_headers: []
            expose_headers: []
            allow_methods: ["GET", "POST", "OPTIONS"]
        "#, @r#"
        apollo::configuration::parse

          × failed to parse value: regex parse error:
          │     [
          │     ^
          │ error: unclosed character class
           ╭─[3:21]
         2 │   - allow_origins: ["https://studio.apollographql.com"]
         3 │     match_origins: ["["]
           ·                     ─┬─
           ·                      ╰── this value could not be parsed
         4 │     allow_credentials: false
           ╰────
        "#);
    }

    // Test that wildcard origins in Policy are rejected
    #[test]
    fn test_wildcard_origin_in_origin_list_rejected() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
          - allow_origins:
            - "*"
        "#, @r#"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::wildcard

          × wildcard "*" value not allowed in a list
           ╭─[3:7]
         2 │   - allow_origins:
         3 │     - "*"
           ·       ─┬─
           ·        ╰── wildcard value not allowed
           ╰────
          help: replace the list by the single string value "*"
        "#);
    }

    #[test]
    fn test_wildcard_in_allow_headers_list_rejected() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
          - allow_headers:
            - "*"
        "#, @r#"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::wildcard

          × wildcard "*" value not allowed in a list
           ╭─[3:7]
         2 │   - allow_headers:
         3 │     - "*"
           ·       ─┬─
           ·        ╰── wildcard value not allowed
           ╰────
          help: replace the list by the single string value "*"
        "#);
    }

    #[test]
    fn test_wildcard_in_allow_methods_list_rejected() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
          - allow_methods:
            - "*"
        "#, @r#"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::wildcard

          × wildcard "*" value not allowed in a list
           ╭─[3:7]
         2 │   - allow_methods:
         3 │     - "*"
           ·       ─┬─
           ·        ╰── wildcard value not allowed
           ╰────
          help: replace the list by the single string value "*"
        "#);
    }

    #[test]
    fn test_wildcard_in_expose_headers_list_rejected() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
          - expose_headers:
            - "*"
        "#, @r#"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::wildcard

          × wildcard "*" value not allowed in a list
           ╭─[3:7]
         2 │   - expose_headers:
         3 │     - "*"
           ·       ─┬─
           ·        ╰── wildcard value not allowed
           ╰────
          help: replace the list by the single string value "*"
        "#);
    }

    // Test that `allow_origins: *` with credentials is rejected
    // This is forbidden by the CORS spec and prevents security issues
    #[test]
    fn test_allow_any_origin_with_credentials_rejected() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
          - allow_origins: "*"
            allow_credentials: true
        "#, @r#"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::illegal_allow_credentials

          × Cannot combine `Access-Control-Allow-Credentials: true` with a wildcard allowlist
           ╭─[2:20]
         1 │ policies:
         2 │   - allow_origins: "*"
           ·                    ─┬─
           ·                     ╰── conflicting wildcard configured here
         3 │     allow_credentials: true
           ·                        ──┬─
           ·                          ╰── Access-Control-Allow-Credentials enabled here
           ╰────
        "#);
    }

    // Test that wildcard headers with credentials are rejected
    // This prevents security issues where credentials could be sent with any header
    #[test]
    fn test_wildcard_headers_with_credentials_rejected() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
          - allow_headers: "*"
            allow_credentials: true
        "#, @r#"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::illegal_allow_credentials

          × Cannot combine `Access-Control-Allow-Credentials: true` with a wildcard allowlist
           ╭─[2:20]
         1 │ policies:
         2 │   - allow_headers: "*"
           ·                    ─┬─
           ·                     ╰── conflicting wildcard configured here
         3 │     allow_credentials: true
           ·                        ──┬─
           ·                          ╰── Access-Control-Allow-Credentials enabled here
           ╰────
        "#);
    }

    // Test that wildcard methods with credentials are rejected
    // This prevents security issues where credentials could be sent with any method
    #[test]
    fn test_wildcard_methods_with_credentials_rejected() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
          - allow_methods: "*"
            allow_credentials: true
        "#, @r#"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::illegal_allow_credentials

          × Cannot combine `Access-Control-Allow-Credentials: true` with a wildcard allowlist
           ╭─[2:20]
         1 │ policies:
         2 │   - allow_methods: "*"
           ·                    ─┬─
           ·                     ╰── conflicting wildcard configured here
         3 │     allow_credentials: true
           ·                        ──┬─
           ·                          ╰── Access-Control-Allow-Credentials enabled here
           ╰────
        "#);
    }

    // Test that wildcard expose headers with credentials are rejected
    // This prevents security issues where any header could be exposed with credentials
    #[test]
    fn test_wildcard_expose_headers_with_credentials_rejected() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
          - expose_headers: "*"
            allow_credentials: true
        "#, @r#"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::illegal_allow_credentials

          × Cannot combine `Access-Control-Allow-Credentials: true` with a wildcard allowlist
           ╭─[2:21]
         1 │ policies:
         2 │   - expose_headers: "*"
           ·                     ─┬─
           ·                      ╰── conflicting wildcard configured here
         3 │     allow_credentials: true
           ·                        ──┬─
           ·                          ╰── Access-Control-Allow-Credentials enabled here
           ╰────
        "#);
    }

    // Test that per-policy wildcard validation is skipped when credentials are disabled
    // This ensures that wildcards are allowed when credentials are not enabled
    #[test]
    fn test_per_policy_wildcard_allowed_when_credentials_disabled() {
        let result = apollo_configuration::ConfigParser::<CorsConfig>::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
        policies:
          - allow_credentials: false
            allow_origins: "*"
            allow_headers: "*"
            allow_methods: "*"
            expose_headers: "*"
        "#,
            );
        assert!(result.is_ok());
    }

    // Test that max_age is properly validated and handled
    // This ensures preflight caching works correctly and prevents invalid configurations
    #[test]
    fn test_max_age_duration_syntax() {
        let _cors = apollo_configuration::ConfigParser::<CorsConfig>::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
            policies:
             - max_age: 1h
        "#,
            )
            .expect("should be valid");

        // Zero max_age should be valid
        let _cors_zero = apollo_configuration::ConfigParser::<CorsConfig>::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
            policies:
             - max_age: 0s
        "#,
            )
            .expect("should be valid");
    }

    #[test]
    fn test_expose_headers_validation() {
        // Valid expose headers
        let _cors = apollo_configuration::ConfigParser::<CorsConfig>::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
        policies:
          - expose_headers: [content-type, x-custom-header]
        "#,
            )
            .expect("should be valid");

        // Invalid expose header
        assert_diagnostic!(CorsConfig, r#"
        policies:
          - expose_headers: ["invalid\nheader"]
        "#, @r#"
        apollo::configuration::parse

          × failed to parse value: invalid HTTP header name
           ╭─[2:22]
         1 │ policies:
         2 │   - expose_headers: ["invalid\nheader"]
           ·                      ────────┬────────
           ·                              ╰── this value could not be parsed
           ╰────
        "#);
    }

    #[test]
    fn test_no_policies() {
        let _cors = apollo_configuration::ConfigParser::<CorsConfig>::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
        # Means CORS is disallowed entirely.
        policies: []
        "#,
            )
            .expect("should parse");
    }

    // Test that complex regex patterns are handled correctly
    // This ensures advanced regex matching works for complex origin patterns
    #[test]
    fn test_regex_patterns() {
        let _cors = apollo_configuration::ConfigParser::<CorsConfig>::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
        policies:
          - allow_origins: []
          - match_origins:
            - "https://(?:www\\.)?example\\.com"
            - "https://api-[0-9]+\\.example\\.com"
        "#,
            )
            .expect("should parse");
    }

    #[test]
    fn test_policy_empty_methods() {
        let cors = apollo_configuration::ConfigParser::<CorsConfig>::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
        policies:
          - allow_origins: [https://example.com]
            allow_methods: []
        "#,
            )
            .expect("should parse");
        assert!(cors.policies[0].allow_methods.is_empty());
    }

    // Tests based on CORS specification table for credentials mode and Access-Control-Allow-Origin combinations
    // https://fetch.spec.whatwg.org/#cors-protocol

    #[test]
    fn test_empty_pna_access_name_cors_configuration() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
        - private_network_access:
            access_name: ""
        "#, @r#"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::pna_name

          × `Private-Network-Access-Name` header value must not be empty.
           ╭─[3:18]
         2 │ - private_network_access:
         3 │     access_name: ""
           ·                  ─┬
           ·                   ╰── must not be empty
           ╰────
        "#);
    }

    #[test]
    fn test_bad_pna_access_name_cors_configuration() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
        - private_network_access:
            access_name: "Bad name" # spaces not allowed
        "#, @r#"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::pna_name

          × `Private-Network-Access-Name` header value can only contain the characters a-z0-9_-.
           ╭─[3:18]
         2 │ - private_network_access:
         3 │     access_name: "Bad name" # spaces not allowed
           ·                  ───────────────┬───────────────
           ·                                 ╰── invalid access name
           ╰────
        "#);
    }

    #[test]
    fn test_long_pna_access_name_cors_configuration() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
        - private_network_access:
            # 250 characters: max is 248
            access_name: "long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_"
        "#, @r#"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::pna_name

          × `Private-Network-Access-Name` header value must be no longer than 248 characters.
           ╭─[4:18]
         3 │     # 250 characters: max is 248
         4 │     access_name: "long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_"
           ·                  ──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────┬─────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
           ·                                                                                                                                                ╰── name is too long
           ╰────
        "#);
    }

    #[test]
    fn test_short_pna_access_id_cors_configuration() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
        - private_network_access:
            access_id: "01:23:45:56:78"
        "#, @r#"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::pna_id

          × `Private-Network-Access-ID` header value must be a 48-bit value presented as 6 hexadecimal bytes separated by colons
           ╭─[3:16]
         2 │ - private_network_access:
         3 │     access_id: "01:23:45:56:78"
           ·                ────────┬───────
           ·                        ╰── invalid access ID
           ╰────
        "#);
    }

    #[test]
    fn test_bad_pna_access_id_cors_configuration() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
        - private_network_access:
            access_id: "0:1:2:3:4:5:5:6:7"
        "#, @r#"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::pna_id

          × `Private-Network-Access-ID` header value must be a 48-bit value presented as 6 hexadecimal bytes separated by colons
           ╭─[3:16]
         2 │ - private_network_access:
         3 │     access_id: "0:1:2:3:4:5:5:6:7"
           ·                ─────────┬─────────
           ·                         ╰── invalid access ID
           ╰────
        "#);
    }

    #[test]
    fn test_non_hex_pna_access_id_cors_configuration() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
        - private_network_access:
            # O is not hexadecimal
            access_id: "O1:23:45:56:78:9A"
        "#, @r#"
        apollo::configuration::schema

          × schema validation error
          ╰─▶ schema validation error

        Error: cors::config::pna_id

          × `Private-Network-Access-ID` header value must be a 48-bit value presented as 6 hexadecimal bytes separated by colons
           ╭─[4:16]
         3 │     # O is not hexadecimal
         4 │     access_id: "O1:23:45:56:78:9A"
           ·                ─────────┬─────────
           ·                         ╰── invalid access ID
           ╰────
        "#);
    }

    #[test]
    fn injected_wildcard_origins_with_credentials_names_the_source() {
        let err = apollo_configuration::ConfigParser::<PolicyConfig>::builder()
            .inject(vec![apollo_configuration::provenance::Injection::env(
                &["allow_origins"],
                serde_json::json!("*"),
                "CORS_ALLOW_ORIGINS",
            )])
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {r#"
                allow_credentials: true
            "#})
            .expect_err("wildcard origins plus credentials");

        struct F<'a>(&'a dyn miette::Diagnostic);
        impl std::fmt::Display for F<'_> {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                miette::MietteHandlerOpts::new()
                    .terminal_links(false)
                    .color(false)
                    .width(160)
                    .build()
                    .debug(self.0, f)
            }
        }
        let report = F(&err).to_string();
        assert!(
            report.contains("CORS_ALLOW_ORIGINS"),
            "the injected wildcard must be named; report was:\n{report}"
        );
        assert!(
            report.contains("allow_credentials"),
            "the document field should keep its span; report was:\n{report}"
        );
    }
}
