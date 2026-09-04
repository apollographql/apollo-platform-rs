//! End-to-end: values injected from outside the document coexist with span-based diagnostics.

use apollo_configuration::ErrorCollector;
use apollo_configuration::ParseYamlOptions;
use apollo_configuration::configuration;
use apollo_configuration::expansion::MapVariables;
use apollo_configuration::provenance::Injection;
use indoc::indoc;
use serde_json::json;
use std::collections::HashMap;

mod common;
use common::print_miette;

/// The document every test below starts from: the endpoint an injection is expected to override.
const DOCUMENT: &str = indoc! {r#"
    telemetry:
      apollo:
        endpoint: https://from-the-file/
"#};

#[configuration]
struct ApolloTelemetry {
    /// Where usage reporting is sent.
    #[allow(unused)]
    endpoint: String,
}

#[configuration]
struct Telemetry {
    #[allow(unused)]
    apollo: ApolloTelemetry,
}

#[configuration]
struct Root {
    #[allow(unused)]
    telemetry: Telemetry,
}

#[configuration]
struct ApolloWithOptionalSibling {
    #[allow(unused)]
    endpoint: String,
    #[allow(unused)]
    other: Option<String>,
}

#[configuration]
struct TelemetryWithOptionalSibling {
    #[allow(unused)]
    apollo: ApolloWithOptionalSibling,
}

#[configuration]
struct RootWithOptionalSibling {
    #[allow(unused)]
    telemetry: TelemetryWithOptionalSibling,
}

#[configuration]
struct ApolloWithRequiredSibling {
    #[allow(unused)]
    endpoint: String,
    #[config(required)]
    #[allow(unused)]
    other: String,
}

#[configuration]
struct TelemetryWithRequiredSibling {
    #[config(required)]
    #[allow(unused)]
    apollo: ApolloWithRequiredSibling,
}

#[configuration]
struct RootWithRequiredSibling {
    #[config(required)]
    #[allow(unused)]
    telemetry: TelemetryWithRequiredSibling,
}

/// A bad value *in the document* keeps its span label — the regression guard for adding
/// provenance. A document value never appears in the provenance map, so this path is unchanged.
#[test]
fn a_bad_document_value_keeps_its_span_label() {
    let err = ParseYamlOptions::default()
        .parse::<Root>(
            r#"
telemetry:
  apollo:
    endpoint: 42
"#,
        )
        .expect_err("42 is not a string");

    let report = print_miette(&err);
    assert!(
        report.contains("endpoint: 42"),
        "expected the document span to be quoted, got:\n{report}"
    );
    assert!(
        !report.contains("environment variable"),
        "a document value must not be attributed to the environment:\n{report}"
    );
}

/// A bad *injected* value names the environment variable that set it, instead of labelling byte 0
/// — there is nothing in the document at that path to point at.
#[test]
fn a_bad_injected_value_names_its_source() {
    let err = ParseYamlOptions::default()
        .inject(vec![Injection::env(
            &["telemetry", "apollo", "endpoint"],
            json!(42),
            "APOLLO_USAGE_REPORTING_INGRESS_URL",
        )])
        .parse::<Root>(DOCUMENT)
        .expect_err("42 is not a string");

    let report = print_miette(&err);
    assert!(
        report.contains("APOLLO_USAGE_REPORTING_INGRESS_URL"),
        "expected the env var to be named, got:\n{report}"
    );
    assert!(
        report.contains("not by your configuration file"),
        "expected the diagnostic to say the file is not at fault, got:\n{report}"
    );
    // The operator's own line is correct, so it must not be quoted as the problem.
    assert!(
        !report.contains("https://from-the-file/"),
        "the operator's correct value must not be blamed:\n{report}"
    );
}

/// A bad injected value from a *CLI flag* names the flag, mirroring the environment-variable case
/// above.
#[test]
fn a_bad_injected_value_from_a_cli_flag_names_its_source() {
    let err = ParseYamlOptions::default()
        .inject(vec![Injection::cli_flag(
            &["telemetry", "apollo", "endpoint"],
            json!(42),
            "--apollo-endpoint",
        )])
        .parse::<Root>(DOCUMENT)
        .expect_err("42 is not a string");

    let report = print_miette(&err);
    assert!(
        report.contains("--apollo-endpoint"),
        "expected the flag to be named, got:\n{report}"
    );
    assert!(
        report.contains("command-line flag"),
        "expected the diagnostic to say a command-line flag set it, got:\n{report}"
    );
}

/// An injected value may itself reference the environment, because injection happens before
/// expansion. This is the router's ordering, and compatibility depends on it.
#[test]
fn an_injected_value_is_still_expanded() {
    let config: Root = ParseYamlOptions::default()
        .variables(MapVariables(HashMap::from([(
            "REPLACE".into(),
            "https://expanded/".into(),
        )])))
        .inject(vec![Injection::env(
            &["telemetry", "apollo", "endpoint"],
            json!("${env.REPLACE}"),
            "SOME_VAR",
        )])
        .parse(DOCUMENT)
        .expect("valid");

    assert_eq!(config.telemetry.apollo.endpoint, "https://expanded/");
}

/// An injected path that contradicts the document's structure is refused rather than clobbering
/// the operator's value: writing an object underneath a path the document made a plain string
/// would otherwise silently replace what the operator wrote. Parsing fails instead of silently
/// dropping the override, so whatever built the injection finds out.
#[test]
fn an_injection_contradicting_the_document_is_refused() {
    let err = ParseYamlOptions::default()
        .inject(vec![Injection::env(
            &["telemetry", "apollo", "endpoint", "nested"],
            json!("https://from-the-env/"),
            "SOME_VAR",
        )])
        .parse::<Root>(DOCUMENT)
        .expect_err("the injection conflicts with the document, so it cannot be applied");

    let report = print_miette(&err);
    assert!(
        report.contains("SOME_VAR"),
        "expected the env var to be named as the source of the conflict, got:\n{report}"
    );
    // The document's non-object value sits at `telemetry.apollo.endpoint`, one level up from
    // the injected path `telemetry.apollo.endpoint.nested` — the message must name the level
    // that's actually occupied, not the injection's own (empty) path.
    assert!(
        report.contains("at `telemetry.apollo.endpoint`"),
        "expected the conflicting document value's own path to be named, got:\n{report}"
    );
}

/// An injection with an empty path is a caller bug — there is nowhere in the document to write
/// it — and is refused the same way a path that contradicts the document's structure is, rather
/// than being dropped with no diagnostic at all.
#[test]
fn an_injection_with_an_empty_path_is_refused_not_silently_dropped() {
    let err = ParseYamlOptions::default()
        .inject(vec![Injection::env(
            &[],
            json!("https://from-the-env/"),
            "SOME_VAR",
        )])
        .parse::<Root>(DOCUMENT)
        .expect_err("an empty injection path has nowhere to write, so it must be refused");

    assert!(
        matches!(
            err,
            apollo_configuration::ConfigError::InjectionRefused { .. }
        ),
        "expected InjectionRefused, got: {err:?}"
    );

    // The rendered text matters as much as the variant: routing this through the conflict
    // wording produced empty backticks, and blamed a document shape that had nothing to do
    // with the refusal.
    let report = print_miette(&err);
    assert!(
        report.contains("was given no configuration path"),
        "an empty path should say so in its own words; report was:\n{report}"
    );
    assert!(
        !report.contains("``"),
        "an empty path must not render as empty backticks; report was:\n{report}"
    );
    assert!(
        !report.contains("non-object value"),
        "the document's shape is not why an empty path is refused; report was:\n{report}"
    );
}

/// A custom `#[config(validate = fn)]` failure on an injected value also names its source,
/// instead of labelling byte 0 — the same guarantee schema errors already have.
#[test]
fn a_custom_validation_failure_on_an_injected_value_names_its_source() {
    #[configuration]
    struct Endpoint {
        #[config(validate = must_be_https)]
        #[allow(unused)]
        value: String,
    }

    fn must_be_https(value: &str, mut errors: ErrorCollector<'_>) {
        if !value.starts_with("https://") {
            errors.report_simple("must use https");
        }
    }

    let err = ParseYamlOptions::default()
        .inject(vec![Injection::env(
            &["value"],
            json!("http://from-the-env/"),
            "SOME_ENDPOINT",
        )])
        .parse::<Endpoint>("value: https://from-the-file/")
        .expect_err("http:// fails the custom validator");

    let report = print_miette(&err);
    // Collapse miette's line-wrapping so the assertions below don't depend on terminal width.
    let flat = report.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains("SOME_ENDPOINT"),
        "expected the env var to be named, got:\n{report}"
    );
    assert!(
        flat.contains("not by your configuration file"),
        "expected the diagnostic to say the file is not at fault, got:\n{report}"
    );
    // The operator's own line is correct, so it must not be quoted as the problem.
    assert!(
        !report.contains("https://from-the-file/"),
        "the operator's correct value must not be blamed:\n{report}"
    );
}

/// A custom `#[config(validate = fn)]` callback can format the invalid value directly into its
/// message — [`ErrorCollector::report_simple`] must scrub it out anyway when the value was
/// injected, the same as a JSON-schema or deserialize error would. The callback here does exactly
/// what a careless implementation might: it interpolates the secret straight into the message.
#[test]
fn report_simple_masks_a_value_the_validator_formats_into_its_own_message() {
    #[configuration]
    struct Endpoint {
        #[config(validate = must_be_https)]
        #[allow(unused)]
        value: String,
    }

    fn must_be_https(value: &str, mut errors: ErrorCollector<'_>) {
        if !value.starts_with("https://") {
            errors.report_simple(format!("`{value}` must start with `https://`"));
        }
    }

    let err = ParseYamlOptions::default()
        .inject(vec![Injection::env(
            &["value"],
            json!("http://super-secret-endpoint/"),
            "SOME_ENDPOINT",
        )])
        .parse::<Endpoint>("value: https://from-the-file/")
        .expect_err("http:// fails the custom validator");

    let report = print_miette(&err);
    assert!(
        report.contains("SOME_ENDPOINT"),
        "expected the env var to be named, got:\n{report}"
    );
    assert!(
        !report.contains("super-secret-endpoint"),
        "the injected value must not reach the diagnostic even though the validator formatted \
         it into the message itself:\n{report}"
    );
}

/// A bad injected value can also fail at deserialization rather than JSON-schema validation —
/// `types::Regex` accepts any string per the schema, but rejects one the `regex` crate can't
/// compile. This still names its source, and — unlike JSON-schema errors, which `.masked()`
/// already covers — the invalid pattern itself must not reach the diagnostic either.
#[test]
fn a_deserialize_time_failure_on_an_injected_value_names_its_source_without_leaking_it() {
    #[configuration]
    struct PatternConfig {
        #[config(required)]
        #[allow(unused)]
        pattern: apollo_configuration::types::Regex,
    }

    let err = ParseYamlOptions::default()
        .inject(vec![Injection::env(
            &["pattern"],
            json!("[super-secret-unclosed-class"),
            "SOME_PATTERN",
        )])
        .parse::<PatternConfig>("pattern: '.*'")
        .expect_err("an unclosed character class is not a valid regex");

    let report = print_miette(&err);
    assert!(
        report.contains("SOME_PATTERN"),
        "expected the env var to be named, got:\n{report}"
    );
    assert!(
        !report.contains("super-secret-unclosed-class"),
        "the injected pattern must not be echoed in the diagnostic:\n{report}"
    );
}

/// A future `Deserialize` impl might embed the raw value directly in its error, the way
/// `regex::Error` does before `types::Regex` sanitizes it. This is the crate's other line of
/// defense: even when a type's own error text isn't sanitized, the generic deserialize-error path
/// never lets an injected value's raw text through.
#[test]
fn a_deserialize_error_that_embeds_the_raw_value_is_still_masked() {
    use apollo_configuration::Validate;
    use serde::Deserialize;
    use std::borrow::Cow;

    #[derive(Debug, Clone)]
    struct LeakyType(#[allow(unused)] String);

    impl<'de> Deserialize<'de> for LeakyType {
        fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
        where
            D: serde::Deserializer<'de>,
        {
            let s = String::deserialize(deserializer)?;
            Err(serde::de::Error::custom(format!(
                "not a valid leaky type: {s}"
            )))
        }
    }

    impl schemars::JsonSchema for LeakyType {
        fn schema_name() -> Cow<'static, str> {
            Cow::Borrowed("LeakyType")
        }
        fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
            String::json_schema(generator)
        }
    }

    impl Validate for LeakyType {}

    #[configuration]
    struct LeakyConfig {
        #[config(required)]
        #[allow(unused)]
        value: LeakyType,
    }

    let err = ParseYamlOptions::default()
        .inject(vec![Injection::env(
            &["value"],
            json!("super-secret-value"),
            "SOME_SECRET",
        )])
        .parse::<LeakyConfig>("value: fine")
        .expect_err("LeakyType always rejects its input");

    let report = print_miette(&err);
    assert!(
        report.contains("SOME_SECRET"),
        "expected the env var to be named, got:\n{report}"
    );
    assert!(
        !report.contains("super-secret-value"),
        "the raw injected value must not reach the diagnostic even though the type's own error \
         message embeds it:\n{report}"
    );
}

/// An injected value can itself be an unrecognized key next to a document field that's otherwise
/// fine. JSON-schema reports this as `AdditionalProperties` against the *parent* container, not
/// the key itself — so the parent's own path is what's in the document, and the injected key's
/// path is one level deeper, a descendant `ProvenanceMap::lookup` never walks down to on its own.
/// The diagnostic must still name the injection, not fall back to a byte-0 span as if the key had
/// no known source.
#[test]
fn an_injected_unexpected_key_names_its_source() {
    let err = ParseYamlOptions::default()
        .inject(vec![Injection::env(
            &["telemetry", "apollo", "unexpected"],
            json!(1),
            "SOME_VAR",
        )])
        .parse::<Root>(DOCUMENT)
        .expect_err("`unexpected` is not a recognized field");

    let report = print_miette(&err);
    assert!(
        report.contains("SOME_VAR"),
        "expected the env var to be named as the source of the unrecognized key, got:\n{report}"
    );
}

/// When both an injected key and a document key are unrecognized in the same object, jsonschema
/// reports them as one combined error. The injected source must be named even when it isn't the
/// first unexpected key in that combined error.
#[test]
fn an_injected_key_is_named_even_when_not_the_first_unexpected_key() {
    let err = ParseYamlOptions::default()
        .inject(vec![Injection::env(
            &["zzz_unexpected_from_env"],
            json!("from-env"),
            "SOME_VAR",
        )])
        .parse::<Root>(indoc! {r#"
            aaa_unexpected_from_document: 1
            telemetry:
              apollo:
                endpoint: https://from-the-file/
        "#})
        .expect_err("both top-level keys are unrecognized");

    let report = print_miette(&err);
    assert!(
        report.contains("SOME_VAR"),
        "expected the injected source to be named even though its key sorts after the \
         document's unrecognized key, got:\n{report}"
    );
}

/// An injection that brings a container into existence owns that container too. A validation
/// error reported against it -- `jsonschema` reports a missing required property at the object,
/// not at the absent field -- has no line in the document to point at, so without attributing the
/// created container it falls back to byte 0 of a document that never mentions the path.
#[test]
fn an_error_against_a_container_an_injection_created_names_the_injection() {
    let err = ParseYamlOptions::default()
        .inject(vec![Injection::env(
            &["telemetry", "apollo", "endpoint"],
            json!("https://from-the-env/"),
            "APOLLO_USAGE_REPORTING_INGRESS_URL",
        )])
        .parse::<RootWithRequiredSibling>("{}")
        .expect_err("the sibling of the injected field is required and absent");

    let report = print_miette(&err);

    assert!(
        report.contains("APOLLO_USAGE_REPORTING_INGRESS_URL"),
        "the container exists only because of the injection, so the injection must be named as \
         the reason it is there; report was:\n{report}"
    );
    // But it must not claim the injection *set* the failing field. It said nothing about
    // `other` -- telling an operator the environment set a value that nothing set is the same
    // class of mis-attribution this feature exists to remove.
    assert!(
        report.contains("this section is here because"),
        "a created container should explain why the path exists, not claim the source set the \
         value that failed; report was:\n{report}"
    );
    assert!(
        !report.contains("this value was set by"),
        "the injection did not set the failing field; report was:\n{report}"
    );
}

/// A validator that reports at the parent after labelling two children -- CORS
/// `allow_credentials` vs a wildcard, SigV4 `body_signing` vs `service_name`. An injection on
/// one child must still be named: provenance used to look only at the report site.
#[test]
fn a_parent_report_names_an_injection_on_a_labelled_child() {
    fn reject_pair(_config: &Pair, mut errors: ErrorCollector<'_>) {
        let labels: Vec<_> = [
            errors.nest("left").label("left here"),
            errors.nest("right").label("right here"),
        ]
        .into_iter()
        .flatten()
        .collect();
        errors.report(miette::diagnostic!(
            labels = labels,
            "left and right cannot be combined"
        ));
    }

    #[configuration(validate = reject_pair)]
    struct Pair {
        #[allow(unused)]
        left: String,
        #[allow(unused)]
        right: String,
    }

    let err = ParseYamlOptions::default()
        .inject(vec![Injection::env(
            &["right"],
            json!("from-env"),
            "RIGHT_VAR",
        )])
        .parse::<Pair>("left: from-the-file\nright: unused\n")
        .expect_err("the pair validator always rejects");

    let report = print_miette(&err);
    assert!(
        report.contains("RIGHT_VAR"),
        "an injection on a labelled child must be named at the parent report; report was:\n{report}"
    );
    assert!(
        report.contains("from-the-file") || report.contains("[1:"),
        "the document child should keep its span; report was:\n{report}"
    );
    assert!(
        !report.contains("from-env"),
        "the injected child's value must not be labelled in the document; report was:\n{report}"
    );
}

/// Two injections at the same path is a caller bug, and silently letting the later one win means
/// a later diagnostic names only that one -- telling an operator that a variable they never set
/// is at fault. Refused, like a conflicting path.
#[test]
fn two_injections_at_the_same_path_are_refused() {
    let err = ParseYamlOptions::default()
        .inject(vec![
            Injection::env(
                &["telemetry", "apollo", "endpoint"],
                json!("https://from-the-deprecated-var/"),
                "APOLLO_DEPRECATED_INGRESS_URL",
            ),
            Injection::env(
                &["telemetry", "apollo", "endpoint"],
                json!("https://from-the-current-var/"),
                "APOLLO_USAGE_REPORTING_INGRESS_URL",
            ),
        ])
        .parse::<Root>("{}")
        .expect_err("the same path was set twice");

    let report = print_miette(&err);

    assert!(
        report.contains("APOLLO_DEPRECATED_INGRESS_URL")
            && report.contains("APOLLO_USAGE_REPORTING_INGRESS_URL"),
        "both variables should be named, so the operator can see which two collided; report \
         was:\n{report}"
    );
}

/// An injection wins over the line the document has at the same path.
#[test]
fn an_injected_value_overrides_the_document() {
    let config: Root = ParseYamlOptions::default()
        .inject(vec![Injection::env(
            &["telemetry", "apollo", "endpoint"],
            json!("https://from-the-env/"),
            "APOLLO_USAGE_REPORTING_INGRESS_URL",
        )])
        .parse(DOCUMENT)
        .expect("valid configuration");

    assert_eq!(config.telemetry.apollo.endpoint, "https://from-the-env/");
}

/// Overrides assembled from more than one source -- an environment variable and a command-line
/// flag, each with its own constructor -- all take effect. `inject` reads as additive, and
/// discarding the earlier call would silently fall back to the document for those paths.
#[test]
fn inject_accumulates_across_calls() {
    let config: RootWithOptionalSibling = ParseYamlOptions::default()
        .inject(vec![Injection::env(
            &["telemetry", "apollo", "endpoint"],
            json!("https://from-the-env/"),
            "APOLLO_USAGE_REPORTING_INGRESS_URL",
        )])
        .inject(vec![Injection::cli_flag(
            &["telemetry", "apollo", "other"],
            json!("from-the-flag"),
            "--other",
        )])
        .parse("{}")
        .expect("valid configuration");

    assert_eq!(config.telemetry.apollo.endpoint, "https://from-the-env/");
    assert_eq!(
        config.telemetry.apollo.other.as_deref(),
        Some("from-the-flag")
    );
}

fn reject_via_report(_value: &String, mut errors: ErrorCollector<'_>) {
    // The path CLAUDE.md steers callers toward: build your own diagnostic and report it, rather
    // than using the convenience method. `span()` is `None` for an injected value, so the label
    // is simply left off rather than pointing at byte 0.
    let labels: Vec<_> = errors.label("set here").into_iter().collect();
    errors.report(miette::diagnostic!(
        code = "example::endpoint_rejected",
        labels = labels,
        help = "use one of the documented endpoints",
        "endpoint is not allowed"
    ));
}

#[configuration]
struct ApolloValidatedViaReport {
    #[config(required, validate = reject_via_report)]
    #[allow(unused)]
    endpoint: String,
}

#[configuration]
struct TelemetryValidatedViaReport {
    #[config(required)]
    #[allow(unused)]
    apollo: ApolloValidatedViaReport,
}

#[configuration]
struct RootValidatedViaReport {
    #[config(required)]
    #[allow(unused)]
    telemetry: TelemetryValidatedViaReport,
}

/// A validator reporting its own diagnostic gets the same attribution as `report_simple`. This is
/// the path the crate's docs and CLAUDE.md both recommend, so covering only the convenience method
/// left the recommended one silently pointing at byte 0.
#[test]
fn a_custom_diagnostic_reported_via_report_names_the_injection() {
    let err = ParseYamlOptions::default()
        .inject(vec![Injection::env(
            &["telemetry", "apollo", "endpoint"],
            json!("https://from-the-env/"),
            "APOLLO_USAGE_REPORTING_INGRESS_URL",
        )])
        .parse::<RootValidatedViaReport>("{}")
        .expect_err("the validator always rejects");

    let report = print_miette(&err);

    assert!(
        report.contains("APOLLO_USAGE_REPORTING_INGRESS_URL"),
        "a diagnostic built by the caller must still name the injection; report was:\n{report}"
    );
    assert!(
        report.contains("endpoint is not allowed"),
        "the caller's own message must survive; report was:\n{report}"
    );
    // `span()` returning `None` is what stops a label being built at all. Before it was an
    // `Option`, a caller had no way to know there was no span and labelled byte 0.
    assert!(
        !report.contains("[1:1]"),
        "an injected value has no document location, so nothing should be labelled; report \
         was:\n{report}"
    );
    // The caller's own error code has to survive being wrapped. A code of this crate's choosing
    // in its place would break any consumer matching on `apollo_errors` codes, and only when the
    // value happened to be injected.
    assert!(
        report.contains("example::endpoint_rejected"),
        "the caller's diagnostic code must survive; report was:\n{report}"
    );
    assert!(
        !report.contains("apollo::configuration::injected_value"),
        "this crate's code must not replace the caller's; report was:\n{report}"
    );
    // The caller's help is the remediation for the failure. Replacing it with the provenance
    // trades the one line that says how to fix the problem for a line about where it came from.
    assert!(
        report.contains("use one of the documented endpoints"),
        "the caller's own help must survive alongside the provenance; report was:\n{report}"
    );
}

/// `jsonschema` reports every unrecognized key in one object as a single error. When one of those
/// keys was injected and another is the operator's own typo, a single verdict tells them their
/// real mistake was made by the environment -- and drops the span that would let them find it.
#[test]
fn a_document_typo_beside_an_injected_key_keeps_its_own_span_and_blame() {
    let err = ParseYamlOptions::default()
        .inject(vec![Injection::env(
            &["zzz_from_env"],
            json!("value"),
            "SOME_VAR",
        )])
        .parse::<Root>("aaa_typo_from_document: 1\n")
        .expect_err("both keys are unexpected");

    let report = print_miette(&err);

    // The injected key is attributed to the variable that set it.
    assert!(
        report.contains("SOME_VAR"),
        "the injected key should name its variable; report was:\n{report}"
    );
    // The document's own typo keeps a span pointing at the line the operator wrote.
    assert!(
        report.contains("aaa_typo_from_document"),
        "the document typo should still be named; report was:\n{report}"
    );
    assert!(
        report.contains("[1:1]") || report.contains("aaa_typo_from_document: 1"),
        "the document typo should keep a span into the document; report was:\n{report}"
    );
}

#[configuration]
struct EndpointRoot {
    #[config(required)]
    #[allow(unused)]
    endpoint: String,
}

/// The changeset advertises that an injected value containing `${env.X}` is still expanded. When
/// that expansion fails, the failure belongs to the injection: the document's line at that path is
/// the one the injection overrode, and labelling it tells the operator their own correct value is
/// at fault while never naming the variable that actually is.
#[test]
fn an_expansion_failure_inside_an_injected_value_names_the_injection() {
    let err = ParseYamlOptions::default()
        .variables(MapVariables(HashMap::new()))
        .inject(vec![Injection::env(
            &["endpoint"],
            json!("${env.MISSING_VAR}"),
            "SOME_VAR",
        )])
        .parse::<EndpointRoot>("endpoint: https://the-operators-correct-value/\n")
        .expect_err("the injected value references a variable that is not set");

    let report = print_miette(&err);

    assert!(
        report.contains("SOME_VAR"),
        "the variable that supplied the failing value must be named; report was:\n{report}"
    );
    assert!(
        !report.contains("the-operators-correct-value"),
        "the operator's own line is not at fault and must not be labelled; report was:\n{report}"
    );
    // Naming the injection says where the value came from, not what to do about it. Without a
    // span to show the reference, the missing variable's name is the only thing that does.
    assert!(
        report.contains("MISSING_VAR"),
        "the variable that is actually missing must be named; report was:\n{report}"
    );
}

/// A bare `${...}` inside an injected value is not a variable reference -- it is a slice of the
/// value. Quoting it back into the error prints a value this crate withholds everywhere else,
/// which for a secret an environment variable supplied means printing the secret.
#[test]
fn a_bare_expansion_inside_an_injected_value_is_not_quoted_back() {
    let err = ParseYamlOptions::default()
        .variables(MapVariables(HashMap::new()))
        .inject(vec![Injection::env(
            &["endpoint"],
            json!("${sup3rs3cret}"),
            "SOME_VAR",
        )])
        .parse::<EndpointRoot>("{}")
        .expect_err("a bare expansion has no `env.` prefix");

    let report = print_miette(&err);

    assert!(
        !report.contains("sup3rs3cret"),
        "the injected value must not be echoed; report was:\n{report}"
    );
    assert!(
        report.contains("SOME_VAR"),
        "the injection must still be named; report was:\n{report}"
    );
}

/// Writing an ancestor after a descendant replaces the whole subtree the descendant put there.
/// This test fails if that pair is accepted. Letting it through drops the swallowed value while
/// the map still attributes the path to the variable that set it, which points an operator at a
/// source whose value is not the one in effect.
#[test]
fn an_injection_that_swallows_an_earlier_one_is_refused() {
    let err = ParseYamlOptions::default()
        .inject(vec![
            Injection::env(
                &["telemetry", "apollo", "endpoint"],
                json!("https://from-the-env/"),
                "APOLLO_INGRESS_URL",
            ),
            Injection::cli_flag(&["telemetry", "apollo"], json!("not-an-object"), "--apollo"),
        ])
        .parse::<Root>("{}")
        .expect_err("the second injection swallows the first");

    let report = print_miette(&err);

    assert!(
        report.contains("APOLLO_INGRESS_URL") && report.contains("--apollo"),
        "both sources should be named so the operator can see which two collided; report \
         was:\n{report}"
    );
}

/// And the same in the other order: a descendant written into a value an earlier injection
/// already owns.
#[test]
fn an_injection_landing_inside_an_earlier_one_is_refused() {
    let err = ParseYamlOptions::default()
        .inject(vec![
            Injection::env(
                &["telemetry", "apollo"],
                json!({"endpoint": "https://from-the-env/"}),
                "APOLLO_BLOCK",
            ),
            Injection::cli_flag(
                &["telemetry", "apollo", "endpoint"],
                json!("https://from-the-flag/"),
                "--endpoint",
            ),
        ])
        .parse::<Root>("{}")
        .expect_err("the second injection lands inside the first");

    let report = print_miette(&err);

    assert!(
        report.contains("APOLLO_BLOCK") && report.contains("--endpoint"),
        "both sources should be named; report was:\n{report}"
    );
}

/// An override replacing a scalar is the point. Replacing a populated object is not: every key
/// under it disappears, including ones the document set and the injection says nothing about.
#[test]
fn an_injection_replacing_a_populated_object_is_refused() {
    let err = ParseYamlOptions::default()
        .inject(vec![Injection::env(
            &["telemetry", "apollo"],
            json!({"endpoint": "https://from-the-env/"}),
            "APOLLO_BLOCK",
        )])
        .parse::<Root>(indoc! {r#"
            telemetry:
              apollo:
                endpoint: https://from-the-file/
                other: keep-me
        "#})
        .expect_err("the injection would drop `other`");

    let report = print_miette(&err);

    assert!(
        report.contains("APOLLO_BLOCK"),
        "the refusal should name the source; report was:\n{report}"
    );
    // The section in the way is an object, so the wording for a scalar in the way sends the
    // operator looking for something that isn't there.
    assert!(
        !report.contains("non-object"),
        "a populated section is not a non-object value; report was:\n{report}"
    );
}
