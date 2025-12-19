//! Cross Origin Resource Sharing (CORS configuration)
//!
//! This module provides configuration structures for CORS (Cross-Origin Resource Sharing) settings.
//!
//! # Default Behavior
//!
//! When the `policies` field is omitted from the CORS config, the router uses a default policy:
//! - **Origins:** `["https://studio.apollographql.com"]`
//! - **Methods:** `["GET", "POST", "OPTIONS"]`
//! - **Allow credentials:** `false`
//! - **Allow any origin:** `false`
//!
//! # Policy Configuration
//!
//! When specifying individual policies within the `policies` array:
//! - **Origins:** Defaults to `["https://studio.apollographql.com"]` when no policies are specified at all.
//!   If you specify any policies, you must explicitly set origins for each policy.
//! - **Match origins:** Defaults to an empty list (no regex matching) unless explicitly set
//! - **Allow credentials:** Has three possible states:
//!   - not specified: Use the global default allow_credentials
//!   - `true`: Enable credentials for this policy
//!   - `false`: Disable credentials for this policy
//! - **Allow headers:** Inherits global headers if empty, otherwise uses policy-specific headers
//! - **Expose headers:** Inherits global headers if empty, otherwise uses policy-specific headers
//! - **Methods:** Has three possible states:
//!   - not specified: Use the global default methods
//!   - `[]` (empty array): No methods allowed for this policy
//!   - `[values]` (with values): Use these specific methods
//! - **Max age:** Has three possible states:
//!   - not specified: Use the global default max_age
//!   - `"0s"` or other duration: Set specific max age for this policy
//!
//! # Origin Matching
//!
//! The router matches request origins against policies in order:
//! 1. **Exact match**: First checks if the origin exactly matches any origin in the policy's `origins` list
//! 2. **Regex match**: If no exact match is found, checks if the origin matches any pattern in the policy's `match_origins` list
//! 3. **No match**: If no policy matches, the request is rejected (no CORS headers are set)
//! # Examples
//!
//! ```yaml
//! # Use global default (Apollo Studio only)
//! cors: {}
//!
//! # Disable all CORS
//! cors:
//!   policies: []
//!
//! # Global methods with policy-specific overrides
//! cors:
//!   methods: [POST]  # Global default
//!   policies:
//!     - origins: [https://app1.com]
//!       # methods not specified - uses global default [POST]
//!     - origins: [https://app2.com]
//!       methods: []  # Explicitly disable all methods
//!     - origins: [https://app3.com]
//!       methods: [GET, DELETE]  # Use specific methods
//!     - origins: [https://api.example.com]
//!       match_origins: ["^https://.*\\.example\\.com$"]  # Regex pattern for subdomains
//!       allow_headers: [content-type, authorization]
//!       # Uses global methods [POST]
//! ```

use apollo_configuration::ErrorCollector;
use apollo_configuration::Validate;
use apollo_configuration::configuration;
use apollo_errors::miette;
use regex::Regex;
use std::str::FromStr;
use std::time::Duration;

const WILDCARD: &str = "*";

#[derive(Debug, Clone)]
pub enum Origins {
    /// Allow any origin ("Access-Control-Allow-Origin: *").
    Any,
    /// Allow a limited set of origins.
    Allowlist(Vec<String>),
}

impl serde::Serialize for Origins {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            Origins::Any => serializer.serialize_str(WILDCARD),
            Origins::Allowlist(list) => serializer.collect_seq(list.iter()),
        }
    }
}

impl<'de> serde::Deserialize<'de> for Origins {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct OriginVisitor;
        impl<'de> serde::de::Visitor<'de> for OriginVisitor {
            type Value = Origins;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str(r#"the wildcard * or a list of origins"#)
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                if v == WILDCARD {
                    Ok(Origins::Any)
                } else {
                    Err(E::invalid_value(serde::de::Unexpected::Str(v), &self))
                }
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::SeqAccess<'de>,
            {
                let mut list = vec![];
                while let Some(origin) = seq.next_element::<String>()? {
                    list.push(origin);
                }
                Ok(Origins::Allowlist(list))
            }
        }

        deserializer.deserialize_any(OriginVisitor)
    }
}

impl Validate for Origins {
    fn validate(&self, mut errors: ErrorCollector<'_>) {
        let Origins::Allowlist(origins) = self else {
            return;
        };

        for (index, origin) in origins.iter().enumerate() {
            let mut errors = errors.nest(index);

            if origin == WILDCARD {
                let span = errors.span();
                errors.report(CorsConfigError::WildcardInList { label: span });
            }

            if origin.ends_with('/') {
                let span = errors.span();
                errors.report(CorsConfigError::TrailingSlashInOrigin { label: span });
            }

            if http::HeaderValue::from_str(origin).is_err() {
                let span = errors.span();
                errors.report(CorsConfigError::InvalidAllowOrigin { label: span });
            }
        }
    }
}

impl From<Vec<String>> for Origins {
    fn from(value: Vec<String>) -> Self {
        Self::Allowlist(value)
    }
}

impl<const N: usize> From<[String; N]> for Origins {
    fn from(value: [String; N]) -> Self {
        Self::Allowlist(value.to_vec())
    }
}

impl Default for Origins {
    fn default() -> Self {
        Self::Allowlist(vec![])
    }
}

impl Origins {
    /// Returns true if the origin is the "*" wildcard origin.
    pub(crate) fn is_any(&self) -> bool {
        matches!(self, Origins::Any)
    }

    /// Returns true if the given origin matches the allow list, or if `self` is the "*" wildcard
    /// origin.
    pub(crate) fn matches(&self, origin: &str) -> bool {
        match self {
            Origins::Any => true,
            Origins::Allowlist(list) => list.iter().any(|allowed_origin| allowed_origin == origin),
        }
    }
}

impl schemars::JsonSchema for Origins {
    fn schema_id() -> std::borrow::Cow<'static, str> {
        "apollo-cors:Origins".into()
    }

    fn schema_name() -> std::borrow::Cow<'static, str> {
        "CorsOrigins".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "oneOf": [
                { "const": WILDCARD },
                Vec::<String>::json_schema(generator)
            ],
        })
    }
}

/// Configuration for a specific set of origins
#[configuration(validate = validate_policy)]
#[derive(bon::Builder)]
pub struct PolicyConfig {
    /// The origins to allow requests from.
    #[builder(into, default)]
    pub allow_origins: Origins,

    /// Regex patterns to match origins against.
    #[serde(with = "serde_regex")]
    #[schemars(with = "Vec<String>")]
    #[builder(default)]
    #[config(skip_validate)]
    pub match_origins: Vec<Regex>,

    /// Allowed request methods for these origins. By default, GET, POST, and OPTIONS are allowed.
    #[config(default = default_cors_methods(), validate = validate_method_list)]
    #[builder(default = default_cors_methods())]
    // TODO(@goto-bus-stop): AnyOrMethods
    pub allow_methods: Vec<String>,

    /// The headers to allow.
    ///
    /// If this value is not set, the server will mirror the client's `Access-Control-Request-Headers`.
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
    #[builder(default)]
    #[config(validate = validate_header_list)]
    // TODO(@goto-bus-stop): AnyOrHeaders
    pub allow_headers: Vec<String>,

    /// Which response headers should be made available to scripts running in the browser
    /// in response to a cross-origin request.
    #[builder(default)]
    #[config(validate = validate_header_list)]
    // TODO(@goto-bus-stop): AnyOrHeaders
    pub expose_headers: Vec<String>,

    /// Specify the duration that the browser can cache the response for a preflight request as
    /// identified by the resource, the HTTP method, and the origin. If not set, every single
    /// cross-origin request will require a preflight request.
    #[serde(deserialize_with = "humantime_serde::deserialize")]
    #[schemars(with = "String")]
    #[config(skip_validate)]
    pub max_age: Option<Duration>,

    /// Set to true to add the `Access-Control-Allow-Credentials` header for these origins
    #[builder(default)]
    pub allow_credentials: bool,

    /// When `Some`, the `Access-Control-Allow-Private-Network` header will be added as well as the
    /// respective headers contained within the policy.
    pub private_network_access: Option<PrivateNetworkAccessPolicyConfig>,
}

fn validate_header_list(list: &[String], mut errors: ErrorCollector<'_>) {
    for (index, element) in list.iter().enumerate() {
        if http::HeaderName::from_str(element.as_str()).is_err() {
            errors.nest(index).report_simple("invalid header name");
        }
    }
}

fn validate_method_list(list: &[String], mut errors: ErrorCollector<'_>) {
    for (index, element) in list.iter().enumerate() {
        if http::Method::from_str(element.as_str()).is_err() {
            errors.nest(index).report_simple("invalid method name");
        }
    }
}

#[configuration]
#[derive(bon::Builder)]
pub struct PrivateNetworkAccessPolicyConfig {
    /// When specified, the `Private-Network-Access-ID` header will be added with the given ID.
    /// The ID must be a 48-bit value presented as 6 hexadecimal bytes separated by colons, e.g.
    /// `01:23:45:67:89:0A`.
    #[config(pattern(
        "^[a-fA-F0-9]{2}:[a-fA-F0-9]{2}:[a-fA-F0-9]{2}:[a-fA-F0-9]{2}:[a-fA-F0-9]{2}:[a-fA-F0-9]{2}$"
    ))]
    #[builder(into)]
    pub access_id: Option<String>,

    /// When `Some`, the `Private-Network-Access-Name` header will be added with the given name.
    /// The name can be at most 248 UTF-8 code units and match a RegEx equivalent to the ECMAScript
    /// RegEx `/^[a-z0-9_-.]+$/.`
    #[config(pattern("^[a-z0-9_.-]+$"), length(min = 1, max = 248))]
    #[builder(into)]
    pub access_name: Option<String>,
}

fn validate_policy(policy: &PolicyConfig, mut errors: ErrorCollector<'_>) {
    if policy.allow_credentials {
        if policy.allow_origins.is_any() {
            let error = CorsConfigError::AllowCredentialsWithWildcard {
                credentials: errors.nest("allow_credentials").span(),
                conflict: errors.nest("allow_origins").span(),
            };
            errors.report(error);
        }

        if let Some(index) = policy.allow_headers.iter().position(|x| x == WILDCARD) {
            let error = CorsConfigError::AllowCredentialsWithWildcard {
                credentials: errors.nest("allow_credentials").span(),
                conflict: errors.nest("allow_headers").nest(index).span(),
            };
            errors.report(error);
        }

        if let Some(index) = policy.allow_methods.iter().position(|x| x == WILDCARD) {
            let error = CorsConfigError::AllowCredentialsWithWildcard {
                credentials: errors.nest("allow_credentials").span(),
                conflict: errors.nest("allow_methods").nest(index).span(),
            };
            errors.report(error);
        }

        if let Some(index) = policy.expose_headers.iter().position(|x| x == WILDCARD) {
            let error = CorsConfigError::AllowCredentialsWithWildcard {
                credentials: errors.nest("allow_credentials").span(),
                conflict: errors.nest("expose_headers").nest(index).span(),
            };
            errors.report(error);
        }
    }
}

fn default_cors_methods() -> Vec<String> {
    vec!["GET".into(), "POST".into(), "OPTIONS".into()]
}

/// Cross origin request configuration.
#[configuration]
#[derive(bon::Builder)]
pub struct CorsConfig {
    /// CORS configurations for different origins. Policies are matched against request origins
    /// in order, first looking for an exact match, then for regex matches.
    ///
    /// If left empty, one policy is configured: one required for Apollo Studio.
    /// If you specify any custom policies and are a user of Apollo Studio, you must explicitly add a policy for it:
    ///
    /// ```yaml
    /// policies:
    ///   - origins: [https://studio.apollographql.com]
    ///   - ... # your own policies
    /// ```
    #[config(default = default_policies())]
    #[builder(into, default = default_policies())]
    pub policies: Vec<PolicyConfig>,
}

fn default_policies() -> Vec<PolicyConfig> {
    vec![PolicyConfig {
        allow_origins: vec!["https://studio.apollographql.com".into()].into(),
        ..Default::default()
    }]
}

#[derive(Debug, apollo_errors::Error, miette::Diagnostic, PartialEq, Eq)]
pub enum CorsConfigError {
    #[error("Invalid CORS configuration: invalid origin")]
    #[diagnostic(
        code(cors::config::trailing_slash),
        help("a serialized origin has no trailing slash")
    )]
    TrailingSlashInOrigin {
        #[label("origin must not have a trailing slash")]
        label: miette::SourceSpan,
    },
    #[error(
        "Invalid CORS configuration: Cannot combine `Access-Control-Allow-Credentials: true` with a wildcard allowlist"
    )]
    #[diagnostic(code(cors::config::illegal_allow_credentials))]
    AllowCredentialsWithWildcard {
        #[label("Access-Control-Allow-Credentials enabled here")]
        credentials: miette::SourceSpan,
        #[label("conflicting wildcard configured here")]
        conflict: miette::SourceSpan,
    },
    #[error(
        r#"Invalid CORS configuration: `Allow-Origins` value could not be parsed as a header value."#
    )]
    #[diagnostic(code(cors::config::allow_origins))]
    InvalidAllowOrigin {
        #[label("not a valid header value")]
        label: miette::SourceSpan,
    },
    #[error(r#"Invalid CORS configuration: wildcard "*" value not allowed in a list"#)]
    #[diagnostic(
        code(cors::config::wildcard),
        help(r#"replace the list by the single string value "*""#)
    )]
    WildcardInList {
        #[label("wildcard value not allowed")]
        label: miette::SourceSpan,
    },
    #[error(
        "Invalid CORS configuration: `Private-Network-Access-Name` header value must not be empty."
    )]
    #[diagnostic(code(cors::config::pna_name))]
    EmptyPrivateNetworkAccessName,
    #[error(
        "Invalid CORS configuration: `Private-Network-Access-Name` header value must be no longer than 248 characters."
    )]
    #[diagnostic(code(cors::config::pna_name))]
    LengthyPrivateNetworkAccessName,
    #[error(
        "Invalid CORS configuration: `Private-Network-Access-Name` header value can only contain the characters a-z0-9_-."
    )]
    #[diagnostic(code(cors::config::pna_name))]
    InvalidPrivateNetworkAccessName,
    #[error(
        "Invalid CORS configuration: `Private-Network-Access-ID` header value must be a 48-bit value presented as 6 hexadecimal bytes separated by colons"
    )]
    #[diagnostic(code(cors::config::pna_id))]
    InvalidPrivateNetworkAccessId,
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_configuration::Configuration;
    use apollo_errors::{ErrorExt, miette::EyreContext as _};

    fn parse_with_diagnostic<T: Configuration>(yaml: &str) -> Result<T, String> {
        let result = apollo_configuration::parse_yaml::<T>(yaml, &Default::default());
        result.map_err(|err| {
            struct F<'a>(&'a dyn miette::Diagnostic);
            impl std::fmt::Display for F<'_> {
                fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    miette::MietteHandlerOpts::new()
                        .color(false)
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
    fn deserialize_origin() {
        #[configuration]
        struct OriginConfig {
            allow_origins: Origins,
        }

        let config: OriginConfig = apollo_configuration::parse_yaml(
            r#"
        allow_origins: "*"
    "#,
            &Default::default(),
        )
        .expect("should parse");

        assert!(matches!(config.allow_origins, Origins::Any));

        let config: OriginConfig = apollo_configuration::parse_yaml(
            r#"
        allow_origins:
          - https://studio.apollographql.com
    "#,
            &Default::default(),
        )
        .expect("should parse");

        let Origins::Allowlist(list) = config.allow_origins else {
            panic!("allow_origins should be a list");
        };
        assert_eq!(list, vec!["https://studio.apollographql.com".to_string()]);

        assert_diagnostic!(OriginConfig, r#"
        allow_origins:
          - "*"
        "#, @r#"
          × schema validation error

        Error: cors::config::wildcard

          × Invalid CORS configuration: wildcard "*" value not allowed in a list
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
          × schema validation error

        Error: cors::config::trailing_slash

          × Invalid CORS configuration: invalid origin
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
        let result = apollo_configuration::parse_yaml::<CorsConfig>(
            r#"
        policies:
          - allow_headers:
            - good-name
        "#,
            &Default::default(),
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
          × schema validation error

        Error: apollo::configuration::validation

          × invalid header name
           ╭─[3:7]
         2 │   - allow_headers:
         3 │     - "bad\nname"
           ·       ─────┬─────
           ·            ╰── invalid header name
           ╰────
        "#);
    }

    #[test]
    fn test_valid_allow_methods_validation() {
        // Valid methods
        let _cors = apollo_configuration::parse_yaml::<CorsConfig>(
            r#"
        policies:
          - allow_methods: [PUT, DELETE]
        "#,
            &Default::default(),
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
          × schema validation error

        Error: apollo::configuration::validation

          × invalid method name
           ╭─[3:7]
         2 │   - allow_methods:
         3 │     - "bad\nname"
           ·       ─────┬─────
           ·            ╰── invalid method name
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
          × schema validation error

        Error: cors::config::allow_origins

          × Invalid CORS configuration: `Allow-Origins` value could not be parsed as a header value.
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
        "#, @r"
        apollo::configuration::parse

          × regex parse error:
          │     [
          │     ^
          │ error: unclosed character class
        ");
    }

    // Test that wildcard origins in Policy are rejected
    #[test]
    fn test_wildcard_origin_in_origin_list_rejected() {
        assert_diagnostic!(CorsConfig, r#"
        policies:
          - allow_origins:
            - "*"
        "#, @r#"
          × schema validation error

        Error: cors::config::wildcard

          × Invalid CORS configuration: wildcard "*" value not allowed in a list
           ╭─[3:7]
         2 │   - allow_origins:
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
          × schema validation error

        Error: cors::config::illegal_allow_credentials

          × Invalid CORS configuration: Cannot combine `Access-Control-Allow-Credentials: true` with a wildcard allowlist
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
          - allow_headers:
            - "*"
            allow_credentials: true
        "#, @r#"
          × schema validation error

        Error: cors::config::illegal_allow_credentials

          × Invalid CORS configuration: Cannot combine `Access-Control-Allow-Credentials: true` with a wildcard allowlist
           ╭─[3:7]
         2 │   - allow_headers:
         3 │     - "*"
           ·       ─┬─
           ·        ╰── conflicting wildcard configured here
         4 │     allow_credentials: true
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
          - allow_methods:
            - "*"
            allow_credentials: true
        "#, @r#"
          × schema validation error

        Error: cors::config::illegal_allow_credentials

          × Invalid CORS configuration: Cannot combine `Access-Control-Allow-Credentials: true` with a wildcard allowlist
           ╭─[3:7]
         2 │   - allow_methods:
         3 │     - "*"
           ·       ─┬─
           ·        ╰── conflicting wildcard configured here
         4 │     allow_credentials: true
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
          - expose_headers:
            - "*"
            allow_credentials: true
        "#, @r#"
          × schema validation error

        Error: cors::config::illegal_allow_credentials

          × Invalid CORS configuration: Cannot combine `Access-Control-Allow-Credentials: true` with a wildcard allowlist
           ╭─[3:7]
         2 │   - expose_headers:
         3 │     - "*"
           ·       ─┬─
           ·        ╰── conflicting wildcard configured here
         4 │     allow_credentials: true
           ·                        ──┬─
           ·                          ╰── Access-Control-Allow-Credentials enabled here
           ╰────
        "#);
    }

    // Test that per-policy wildcard validation is skipped when credentials are disabled
    // This ensures that wildcards are allowed when credentials are not enabled
    #[test]
    fn test_per_policy_wildcard_allowed_when_credentials_disabled() {
        let result = apollo_configuration::parse_yaml::<CorsConfig>(
            r#"
        policies:
          - allow_credentials: false
            allow_origins: "*"
            allow_headers: ["*"]
            allow_methods: ["*"]
            expose_headers: ["*"]
        "#,
            &Default::default(),
        );
        assert!(result.is_ok());
    }

    // Test that max_age is properly validated and handled
    // This ensures preflight caching works correctly and prevents invalid configurations
    #[test]
    fn test_max_age_duration_syntax() {
        let _cors = apollo_configuration::parse_yaml::<CorsConfig>(
            r#"
            policies:
             - max_age: 1h
        "#,
            &Default::default(),
        )
        .expect("should be valid");

        // Zero max_age should be valid
        let _cors_zero = apollo_configuration::parse_yaml::<CorsConfig>(
            r#"
            policies:
             - max_age: 0s
        "#,
            &Default::default(),
        )
        .expect("should be valid");
    }

    #[test]
    fn test_expose_headers_validation() {
        // Valid expose headers
        let _cors = apollo_configuration::parse_yaml::<CorsConfig>(
            r#"
        policies:
          - expose_headers: [content-type, x-custom-header]
        "#,
            &Default::default(),
        )
        .expect("should be valid");

        // Invalid expose header
        assert_diagnostic!(CorsConfig, r#"
        policies:
          - expose_headers: ["invalid\nheader"]
        "#, @r#"
          × schema validation error

        Error: apollo::configuration::validation

          × invalid header name
           ╭─[2:22]
         1 │ policies:
         2 │   - expose_headers: ["invalid\nheader"]
           ·                      ────────┬────────
           ·                              ╰── invalid header name
           ╰────
        "#);
    }

    #[test]
    fn test_no_policies() {
        let cors = CorsConfig::builder().policies(vec![]).build();
        let result = apollo_configuration::validate(cors);
        assert!(result.is_ok());
    }

    // Test that complex regex patterns are handled correctly
    // This ensures advanced regex matching works for complex origin patterns
    // XXX(@goto-bus-stop): this would be useful when parsing from yaml, not with the builder
    #[test]
    fn test_regex_patterns() {
        let _cors = apollo_configuration::parse_yaml::<CorsConfig>(
            r#"
        policies:
          - allow_origins: []
          - match_origins:
            - "https://(?:www\\.)?example\\.com"
            - "https://api-[0-9]+\\.example\\.com"
        "#,
            &Default::default(),
        )
        .expect("should parse");
    }

    #[test]
    fn test_policy_empty_methods() {
        let cors = apollo_configuration::parse_yaml::<CorsConfig>(
            r#"
        policies:
          - allow_origins: [https://example.com]
          - allow_methods: []
        "#,
            &Default::default(),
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
          × schema validation error

        Error: apollo::configuration::validation

          × {"access_name":""} is not valid under any of the schemas listed in the 'anyOf' keyword
           ╭─[3:5]
         2 │ - private_network_access:
         3 │     access_name: ""
           ·     ────────┬───────
           ·             ╰── {"access_name":""} is not valid under any of the schemas listed in the 'anyOf' keyword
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
          × schema validation error

        Error: apollo::configuration::validation

          × {"access_name":"Bad name"} is not valid under any of the schemas listed in the 'anyOf' keyword
           ╭─[3:5]
         2 │ - private_network_access:
         3 │     access_name: "Bad name" # spaces not allowed
           ·     ──────────────────────┬──────────────────────
           ·                           ╰── {"access_name":"Bad name"} is not valid under any of the schemas listed in the 'anyOf' keyword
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
          × schema validation error

        Error: apollo::configuration::validation

          × {"access_name":"long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long
          │ _name_long_name_long_name_"} is not valid under any of the schemas listed in the 'anyOf' keyword
           ╭─[4:5]
         3 │     # 250 characters: max is 248
         4 │     access_name: "long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_"
           ·     ─────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────┬────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
           ·                                                                                                                                          ╰── {"access_name":"long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_long_name_"} is not valid under any of the schemas listed in the 'anyOf' keyword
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
          × schema validation error

        Error: apollo::configuration::validation

          × {"access_id":"01:23:45:56:78"} is not valid under any of the schemas listed in the 'anyOf' keyword
           ╭─[3:5]
         2 │ - private_network_access:
         3 │     access_id: "01:23:45:56:78"
           ·     ──────────────┬─────────────
           ·                   ╰── {"access_id":"01:23:45:56:78"} is not valid under any of the schemas listed in the 'anyOf' keyword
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
          × schema validation error

        Error: apollo::configuration::validation

          × {"access_id":"0:1:2:3:4:5:5:6:7"} is not valid under any of the schemas listed in the 'anyOf' keyword
           ╭─[3:5]
         2 │ - private_network_access:
         3 │     access_id: "0:1:2:3:4:5:5:6:7"
           ·     ───────────────┬───────────────
           ·                    ╰── {"access_id":"0:1:2:3:4:5:5:6:7"} is not valid under any of the schemas listed in the 'anyOf' keyword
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
          × schema validation error

        Error: apollo::configuration::validation

          × {"access_id":"O1:23:45:56:78:9A"} is not valid under any of the schemas listed in the 'anyOf' keyword
           ╭─[4:5]
         3 │     # O is not hexadecimal
         4 │     access_id: "O1:23:45:56:78:9A"
           ·     ───────────────┬───────────────
           ·                    ╰── {"access_id":"O1:23:45:56:78:9A"} is not valid under any of the schemas listed in the 'anyOf' keyword
           ╰────
        "#);
    }
}
