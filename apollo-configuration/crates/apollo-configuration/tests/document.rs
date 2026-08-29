//! End-to-end: the validated document, the pre-validation transform hook, and how the two
//! interact with secret redaction and provenance.

use apollo_configuration::ParseYamlOptions;
use apollo_configuration::configuration;
use apollo_redaction::Redacted;
use serde_json::json;

mod common;
use common::print_miette;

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
    #[config(default = false)]
    #[allow(unused)]
    enabled: bool,
}

/// [`ParseYamlOptions::parse_with_document`] hands back the same JSON schema validation ran
/// against, matching what the typed result was built from.
#[test]
fn document_matches_what_was_validated() {
    let (config, document): (Root, _) = ParseYamlOptions::default()
        .parse_with_document(
            r#"
telemetry:
  apollo:
    endpoint: https://example.com/
enabled: true
"#,
        )
        .expect("valid configuration");

    assert!(config.enabled);
    assert_eq!(
        document.value(),
        &json!({
            "telemetry": { "apollo": { "endpoint": "https://example.com/" } },
            "enabled": true,
        })
    );
}

/// A field never written by the operator keeps its `#[config(default = ...)]` value in `T`, but
/// the document handed back is the JSON instance schema validation actually ran against — before
/// `T`'s own `Deserialize` impl fills in that default. A consumer walking the document generically
/// therefore sees an omitted field as absent, not as its default value.
#[test]
fn document_does_not_carry_defaults_only_t_applies() {
    let (config, document): (Root, _) = ParseYamlOptions::default()
        .parse_with_document(
            r#"
telemetry:
  apollo:
    endpoint: https://example.com/
"#,
        )
        .expect("valid configuration");

    assert!(!config.enabled, "T gets the declared default");
    assert!(
        document.value().get("enabled").is_none(),
        "the document must not invent a value the operator never wrote: {:?}",
        document.value()
    );
}

/// [`apollo_configuration::Document::secret_paths`] names every path a [`Redacted`] field covers,
/// so a consumer walking the document generically can skip them without re-deriving the schema.
#[test]
fn secret_paths_names_every_redacted_field() {
    #[configuration]
    struct Credentials {
        #[allow(unused)]
        password: Redacted<String>,
    }

    #[configuration]
    struct Config {
        #[allow(unused)]
        credentials: Credentials,
        #[allow(unused)]
        host: String,
    }

    let (_config, document): (Config, _) = ParseYamlOptions::default()
        .parse_with_document(
            r#"
credentials:
  password: hunter2
host: example.com
"#,
        )
        .expect("valid configuration");

    assert_eq!(
        document.secret_paths().collect::<Vec<_>>(),
        vec!["/credentials/password"]
    );
    // The document itself is not redacted — only the diagnostic snippet ever is.
    assert_eq!(
        document.value().pointer("/credentials/password"),
        Some(&json!("hunter2"))
    );
}

/// [`ParseYamlOptions::transform`] runs before validation, so its output — not the legacy shape
/// the operator actually wrote — is what the schema checks. Without the transform, this document
/// would fail with an unrecognized `legacy_endpoint` field.
#[test]
fn transform_output_is_what_gets_validated() {
    #[configuration]
    struct Config {
        #[allow(unused)]
        endpoint: String,
    }

    let config: Config = ParseYamlOptions::default()
        .transform("rename_legacy_endpoint", |mut document| {
            if let Some(value) = document
                .as_object_mut()
                .and_then(|obj| obj.remove("legacy_endpoint"))
            {
                document["endpoint"] = value;
            }
            document
        })
        .parse("legacy_endpoint: https://example.com/")
        .expect("the transform renames the legacy field before validation runs");

    assert_eq!(config.endpoint, "https://example.com/");
}

/// A value the transform wrote fails validation without a document span to point at — it names
/// the transform instead, the same way an injected value names its environment variable or CLI
/// flag rather than pointing at byte 0.
#[test]
fn a_bad_value_the_transform_wrote_names_the_transform_not_a_wrong_span() {
    #[configuration]
    struct Config {
        #[allow(unused)]
        endpoint: String,
    }

    let err = ParseYamlOptions::default()
        .transform("rename_legacy_endpoint", |mut document| {
            if let Some(value) = document
                .as_object_mut()
                .and_then(|obj| obj.remove("legacy_endpoint"))
            {
                document["endpoint"] = value;
            }
            document
        })
        .parse::<Config>("legacy_endpoint: 42")
        .expect_err("42 is not a string");

    let report = print_miette(&err);
    assert!(
        report.contains("rename_legacy_endpoint"),
        "expected the transform to be named as the source, got:\n{report}"
    );
}

/// A field the transform never touched keeps its ordinary document span — only the paths a
/// transform actually changed lose span-based diagnostics.
#[test]
fn an_untouched_field_still_gets_a_document_span() {
    #[configuration]
    struct Config {
        #[allow(unused)]
        endpoint: String,
        #[allow(unused)]
        port: u16,
    }

    let err = ParseYamlOptions::default()
        .transform("no-op", |document| document)
        .parse::<Config>(
            r#"
endpoint: https://example.com/
port: not-a-number
"#,
        )
        .expect_err("`not-a-number` is not a u16");

    let report = print_miette(&err);
    assert!(
        report.contains("port: not-a-number"),
        "expected the document span to be quoted for an untouched field, got:\n{report}"
    );
    assert!(
        !report.contains("no-op"),
        "an untouched field must not be attributed to the transform, got:\n{report}"
    );
}

/// A transform that renames a field into one that becomes secret must not leave that value's
/// plaintext visible under its old, since-abandoned key — even though that key isn't part of the
/// document [`ParseYamlOptions::parse_with_document`] or a diagnostic's schema walk ever visits
/// again. This is the interaction the transform hook creates with secret redaction: without the
/// fallback in `apollo_configuration::secrets`, the plaintext would survive in a diagnostic's
/// document snippet under its old key.
#[test]
fn a_secret_moved_by_a_transform_does_not_leak_its_old_key() {
    #[configuration]
    struct Config {
        #[allow(unused)]
        password: Redacted<String>,
        #[allow(unused)]
        port: u16,
    }

    let err = ParseYamlOptions::default()
        .transform("rename_legacy_password", |mut document| {
            if let Some(value) = document
                .as_object_mut()
                .and_then(|obj| obj.remove("legacy_password"))
            {
                document["password"] = value;
            }
            document
        })
        .parse::<Config>(
            r#"
legacy_password: hunter2
port: not-a-number
"#,
        )
        .expect_err("`not-a-number` is not a u16");

    let report = print_miette(&err);
    assert!(
        !report.contains("hunter2"),
        "the secret's old key must not leak its value once renamed into a secret field:\n{report}"
    );
}
