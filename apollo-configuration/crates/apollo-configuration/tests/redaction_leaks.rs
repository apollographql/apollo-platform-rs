//! A `Redacted<T>` field's value must never reach a rendered diagnostic — not in the message, and
//! not in the snippet `miette` prints around a label.
//!
//! The message is scrubbed by `Redacted<T>`'s own `Deserialize` impl once a field has become a
//! typed `Redacted<T>`. Two other places produce a message from a secret value before that ever
//! happens: JSON Schema validation, which runs on the untyped document and quotes the offending
//! value in its own message, and `miette`'s snippet rendering, which prints a slice of the whole
//! document `source_code` around a label regardless of what the diagnostic is actually about.
//! Both are covered by the schema annotation `Redacted<T>`'s `JsonSchema` impl adds and by the
//! redacted copy of the document `apollo_configuration` attaches in place of the real one.
//!
//! An env-sourced secret (`${env.X}`) is the one case none of this needs to touch: `source_code`
//! is the document as written, captured before expansion, so it already holds the reference
//! rather than the resolved value.

use apollo_configuration::ConfigParser;
use apollo_configuration::ErrorCollector;
use apollo_configuration::configuration;
use apollo_configuration::expansion::EnvVariables;
use apollo_configuration::provenance::Injection;
use apollo_configuration::types::Url;
use apollo_redaction::Redacted;
use indoc::indoc;
use std::collections::HashMap;

mod common;
use common::print_miette;

#[configuration]
struct Redis {
    #[config(required)]
    password: Redacted<String>,
    #[config(required)]
    pool_size: u32,
}

#[configuration]
struct Root {
    #[config(required)]
    redis: Redis,
}

#[test]
fn inline_secret_does_not_leak_via_the_snippet_of_an_unrelated_error() {
    let err = ConfigParser::<Root>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
redis:
  password: hunter2-inline-secret
  pool_size: "not a number"
"#,
        )
        .expect_err("pool_size is not a number");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-inline-secret"),
        "the neighbouring field's secret must not appear in the report; report was:\n{report}"
    );
    assert!(
        report.contains("[REDACTED]"),
        "the redacted region should still be visible as a placeholder; report was:\n{report}"
    );
    assert!(
        report.contains("pool_size"),
        "the actual error, on the unrelated field, should still be reported; report was:\n{report}"
    );
}

#[test]
fn schema_validation_message_does_not_contain_the_secret_value() {
    let err = ConfigParser::<Root>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
redis:
  password: [hunter2-as-a-list]
  pool_size: 5
"#,
        )
        .expect_err("password is a list, not a string");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-as-a-list"),
        "the secret must not appear in the validation message or its snippet; report was:\n{report}"
    );
}

#[test]
fn env_sourced_secrets_still_do_not_leak_into_the_snippet() {
    let err = common::parse_config_with_vars::<Root>(
        indoc! {r#"
            redis:
              password: ${env.REDIS_PASSWORD}
              pool_size: "not a number"
        "#},
        &[("REDIS_PASSWORD", "hunter2-from-env")],
    )
    .expect_err("pool_size is not a number");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-from-env"),
        "an env-sourced secret must never reach a diagnostic; report was:\n{report}"
    );
    assert!(
        report.contains("REDIS_PASSWORD"),
        "the unexpanded reference is not sensitive and should still be shown; report was:\n{report}"
    );
}

#[test]
fn expansion_error_does_not_leak_a_neighboring_secret() {
    let err = ConfigParser::<Root>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
redis:
  password: hunter2-expansion-neighbor
  pool_size: ${env.REDACTION_LEAKS_MISSING_VAR}
"#,
        )
        .expect_err("the env var is not present");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-expansion-neighbor"),
        "an expansion error must not leak an unrelated secret elsewhere in the document; report was:\n{report}"
    );
    assert!(
        report.contains("[REDACTED]"),
        "the redacted region should still be visible as a placeholder; report was:\n{report}"
    );
}

#[configuration]
struct WithSecretAndBadNumber {
    #[config(required)]
    password: Redacted<String>,
    #[config(required)]
    count: u32,
}

#[test]
fn yaml_structural_error_does_not_leak_a_neighboring_secret() {
    // `yaml_to_json` rejects NaN/Infinity while converting the raw YAML value into JSON, before
    // any field's declared type is even consulted — `count`'s being `u32` isn't what's tested
    // here.
    let err = ConfigParser::<WithSecretAndBadNumber>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
password: hunter2-yaml-structural
count: .nan
"#,
        )
        .expect_err("NaN is not supported");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-yaml-structural"),
        "a YAML structural-conversion error must not leak an unrelated secret; report was:\n{report}"
    );
    assert!(
        report.contains("[REDACTED]"),
        "the redacted region should still be visible as a placeholder; report was:\n{report}"
    );
}

#[configuration]
struct WithOptionalSecret {
    secret: Option<Redacted<String>>,
    #[config(required)]
    pool_size: u32,
}

#[test]
fn optional_secret_field_does_not_leak_via_the_snippet_of_an_unrelated_error() {
    let err = ConfigParser::<WithOptionalSecret>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
secret: hunter2-optional-secret
pool_size: "not a number"
"#,
        )
        .expect_err("pool_size is not a number");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-optional-secret"),
        "the optional field's secret must not appear in the report; report was:\n{report}"
    );
    assert!(
        report.contains("[REDACTED]"),
        "the redacted region should still be visible as a placeholder; report was:\n{report}"
    );
    assert!(
        report.contains("pool_size"),
        "the actual error, on the unrelated field, should still be reported; report was:\n{report}"
    );
}

#[configuration]
struct WithUrl {
    #[config(required)]
    endpoint: Redacted<Url>,
}

#[test]
fn scrubbed_message_is_not_undone_by_the_snippet() {
    let err = ConfigParser::<WithUrl>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml("endpoint: '://user:hunter2-in-url@host'")
        .expect_err("not a valid URL");

    // `Redacted<Url>`'s own `Deserialize` impl already withholds the value from the message.
    assert_eq!(
        format!("{err}"),
        "failed to parse value: failed to parse 'Url'"
    );

    let report = print_miette(&err);
    assert!(
        !report.contains("hunter2-in-url"),
        "the snippet must not reintroduce what the message withheld; report was:\n{report}"
    );
    assert!(
        report.contains("[REDACTED]"),
        "the redacted region should still be visible as a placeholder; report was:\n{report}"
    );
}

#[configuration]
struct WithCustomValidatedSecret {
    #[config(required, validate = reject_secret)]
    password: Redacted<String>,
}

fn reject_secret(_password: &Redacted<String>, mut errors: ErrorCollector<'_>) {
    errors.report_simple("password is not allowed");
}

#[test]
fn custom_validation_failure_on_a_secret_field_does_not_leak_the_value() {
    let err = ConfigParser::<WithCustomValidatedSecret>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
password: hunter2-custom-validated
"#,
        )
        .expect_err("the custom validator always rejects the value");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-custom-validated"),
        "a custom validation error on a secret field must not leak its value; report was:\n{report}"
    );
    assert!(
        report.contains("[REDACTED]"),
        "the redacted region should still be visible as a placeholder; report was:\n{report}"
    );
}

#[configuration]
struct WithCustomValidatorThatQuotesTheSecret {
    #[config(required, validate = reject_and_quote_secret)]
    password: Redacted<String>,
}

fn reject_and_quote_secret(password: &Redacted<String>, mut errors: ErrorCollector<'_>) {
    // A `Validate` impl is Rust code with access to `unredact()`; nothing stops it from
    // formatting the decoded value straight into its message, the one way a secret can still
    // reach a diagnostic after `Redacted<T>`'s own scrubbing.
    errors.report_simple(format!(
        "{} is not an allowed password",
        password.unredact()
    ));
}

#[test]
fn custom_validation_message_that_quotes_the_secret_is_replaced() {
    let err = ConfigParser::<WithCustomValidatorThatQuotesTheSecret>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
password: hunter2-quoted-in-message
"#,
        )
        .expect_err("the custom validator always rejects the value");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-quoted-in-message"),
        "a message that quotes the raw secret value must be replaced; report was:\n{report}"
    );
}

#[configuration]
struct WithNumericSecret {
    #[config(required, validate = reject_and_quote_numeric_secret)]
    account: Redacted<u64>,
}

fn reject_and_quote_numeric_secret(account: &Redacted<u64>, mut errors: ErrorCollector<'_>) {
    errors.report_simple(format!("account {} is not allowed", account.unredact()));
}

/// Custom validation messages containing an injected numeric secret are masked.
#[test]
fn custom_validation_message_that_quotes_an_injected_numeric_secret_is_replaced() {
    let err = ConfigParser::<WithNumericSecret>::builder()
        .inject(vec![Injection::env(
            &["account"],
            serde_json::json!(987654321u64),
            "SOME_VAR",
        )])
        .build()
        .unwrap()
        .parse_yaml("{}")
        .expect_err("the custom validator always rejects the value");

    let report = print_miette(&err);

    assert!(
        !report.contains("987654321"),
        "an injected numeric secret must be masked the same as one written in the document; \
         report was:\n{report}"
    );
    assert!(
        report.contains("SOME_VAR"),
        "the source that supplied the value is still named; report was:\n{report}"
    );
}

/// Custom validation messages containing a numeric secret from YAML are masked.
#[test]
fn custom_validation_message_that_quotes_a_document_numeric_secret_is_replaced() {
    let err = ConfigParser::<WithNumericSecret>::builder()
        .build()
        .unwrap()
        .parse_yaml("account: 987654321\n")
        .expect_err("the custom validator always rejects the value");

    let report = print_miette(&err);

    assert!(
        !report.contains("987654321"),
        "a message quoting a numeric secret must be replaced; report was:\n{report}"
    );
}

#[test]
fn custom_validation_message_that_quotes_a_quoted_yaml_secret_is_replaced() {
    // The YAML value itself is quoted here, unlike the sibling test above: the field's span
    // covers the surrounding `"..."`, but `password.unredact()` yields the value with no quotes.
    let err = ConfigParser::<WithCustomValidatorThatQuotesTheSecret>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
password: "hunter2-quoted-yaml"
"#,
        )
        .expect_err("the custom validator always rejects the value");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-quoted-yaml"),
        "a message that quotes the raw secret value must be replaced even when the YAML scalar \
         itself was quoted; report was:\n{report}"
    );
}

#[configuration]
struct WithCustomValidatorThatDescribesTheSecret {
    #[config(required, validate = reject_short_password)]
    password: Redacted<String>,
}

fn reject_short_password(password: &Redacted<String>, mut errors: ErrorCollector<'_>) {
    let len = password.unredact().len();
    if len < 40 {
        errors.report_simple(format!(
            "password must be at least 40 characters, got {len}"
        ));
    }
}

#[test]
fn custom_validation_message_that_only_describes_the_secret_is_kept() {
    let err = ConfigParser::<WithCustomValidatorThatDescribesTheSecret>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
password: too-short
"#,
        )
        .expect_err("the password is shorter than the minimum");

    let report = print_miette(&err);

    // The message describes the secret (its length) without quoting it, so it's safe to keep:
    // scrubbing every message on a secret field, whether or not it actually embeds the value,
    // would throw away this kind of useful, non-leaking diagnostic.
    assert!(
        report.contains("must be at least 40 characters"),
        "a message that only describes the secret, without quoting it, should be kept as written; report was:\n{report}"
    );
    assert!(
        !report.contains("too-short"),
        "the secret's own snippet must still be redacted; report was:\n{report}"
    );
}

#[configuration]
struct WithCustomValidatedSecretViaReport {
    #[config(required, validate = reject_secret_via_report)]
    password: Redacted<String>,
}

fn reject_secret_via_report(_password: &Redacted<String>, mut errors: ErrorCollector<'_>) {
    // Unlike `report_simple`, this builds its own diagnostic from `errors.span()` directly —
    // exercising the same path `apollo-cors` and `apollo-opentelemetry` use for their own
    // `ErrorCollector::report` diagnostics.
    let labels: Vec<_> = errors.label("not allowed").into_iter().collect();
    errors.report(miette::diagnostic!(
        code = "test::secret_rejected",
        labels = labels,
        "password is not allowed",
    ));
}

#[test]
fn custom_validation_via_report_on_a_secret_field_maps_the_label_onto_the_redacted_document() {
    let err = ConfigParser::<WithCustomValidatedSecretViaReport>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
password: hunter2-via-report
"#,
        )
        .expect_err("the custom validator always rejects the value");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-via-report"),
        "a label built from `ErrorCollector::span()` must already point at the redacted document, \
         not the original one; report was:\n{report}"
    );
    assert!(
        report.contains("[REDACTED]"),
        "the redacted region should still be visible as a placeholder; report was:\n{report}"
    );
}

#[configuration]
struct InnerCreds {
    #[config(range(min = 1, max = 100))]
    port: u32,
}

#[configuration]
struct WithNestedSecretStruct {
    #[config(required)]
    creds: Redacted<InnerCreds>,
    #[config(required)]
    pool_size: u32,
}

#[test]
fn nested_field_inside_a_secret_struct_redacts_the_whole_struct_span() {
    let err = ConfigParser::<WithNestedSecretStruct>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
creds:
  port: 99999999
pool_size: 5
"#,
        )
        .expect_err("port is out of range");

    let report = print_miette(&err);

    assert!(
        !report.contains("99999999"),
        "a field nested inside a Redacted<Struct> must not leak its own value; report was:\n{report}"
    );
    assert!(
        report.contains("[REDACTED]"),
        "the whole secret struct should be shown as one placeholder; report was:\n{report}"
    );
}

#[configuration]
struct WithSecretMap {
    #[config(required)]
    tokens: HashMap<String, Redacted<String>>,
    #[config(required)]
    pool_size: u32,
}

#[test]
fn hashmap_of_secrets_does_not_leak_via_the_snippet_of_an_unrelated_error() {
    let err = ConfigParser::<WithSecretMap>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
tokens:
  service_a: hunter2-map-secret
pool_size: "not a number"
"#,
        )
        .expect_err("pool_size is not a number");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-map-secret"),
        "a HashMap<String, Redacted<T>> value must not leak via an unrelated error; report was:\n{report}"
    );
    assert!(
        report.contains("[REDACTED]"),
        "the redacted region should still be visible as a placeholder; report was:\n{report}"
    );
}

#[configuration]
struct WithSecretList {
    #[config(required)]
    urls: Vec<Redacted<Url>>,
    #[config(required)]
    pool_size: u32,
}

#[test]
fn vec_of_secrets_does_not_leak_via_the_snippet_of_an_unrelated_error() {
    let err = ConfigParser::<WithSecretList>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
urls:
  - "redis://user:hunter2-in-list@host:6379"
pool_size: "not a number"
"#,
        )
        .expect_err("pool_size is not a number");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-in-list"),
        "a Vec<Redacted<T>> element must not leak via an unrelated error; report was:\n{report}"
    );
    assert!(
        report.contains("[REDACTED]"),
        "the redacted region should still be visible as a placeholder; report was:\n{report}"
    );
}

#[configuration]
struct WithOptionalNestedSecretStruct {
    redis: Option<Redis>,
}

#[test]
fn anyof_error_on_a_document_parent_masks_injected_descendants() {
    for (yaml, password) in [
        ("redis: {}\n", serde_json::json!(["injected-secret"])),
        (
            indoc! {r#"
                redis:
                  pool_size: invalid
            "#},
            serde_json::json!("injected-secret"),
        ),
    ] {
        let err = ConfigParser::<WithOptionalNestedSecretStruct>::builder()
            .inject([Injection::env(
                &["redis", "password"],
                password,
                "REDIS_PASSWORD",
            )])
            .build()
            .unwrap()
            .parse_yaml(yaml)
            .expect_err("the optional Redis configuration is invalid");

        let report = print_miette(&err);
        assert!(!report.contains("injected-secret"), "{report}");
        assert!(report.contains("REDIS_PASSWORD"), "{report}");
        assert!(report.contains("anyOf"), "{report}");
        assert!(report.contains("redis:"), "{report}");
    }
}

#[test]
fn anyof_error_on_the_optional_wrapper_does_not_embed_the_nested_secret() {
    // `Option<Redis>` schematizes as `anyOf: [Redis, null]`. Neither alternative matches this
    // instance (it's neither `null` nor a `Redis` with a valid `pool_size`), so `jsonschema`
    // reports the `anyOf` failure at `/redis` itself, serializing the whole rejected value —
    // including `password` — into its own message.
    let err = ConfigParser::<WithOptionalNestedSecretStruct>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
redis:
  password: hunter2-anyof
  pool_size: "nope"
"#,
        )
        .expect_err("pool_size is not a number, so neither anyOf alternative matches");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-anyof"),
        "an anyOf error at an ancestor of a secret must not embed the secret in its own \
         message; report was:\n{report}"
    );
}

#[configuration]
struct RedisPasswordOnly {
    #[config(required)]
    password: Redacted<String>,
}

#[configuration]
struct WithRedisPasswordOnlyObject {
    #[config(required)]
    redis: RedisPasswordOnly,
}

#[test]
fn a_sequence_where_the_schema_expects_a_mapping_does_not_leak_the_secret_past_the_mismatch() {
    // A common YAML slip: `redis` is written as a sequence of one mapping instead of a mapping.
    // The schema for `redis` describes an object (`properties: { password }`), so the
    // instance-driven walk that looks for `password`'s secret span never gets to run — the
    // schema has no `items` for it to follow into the sequence.
    let err = ConfigParser::<WithRedisPasswordOnlyObject>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
redis:
  - password: hunter2-parent-type
"#,
        )
        .expect_err("redis is a sequence where a mapping was expected");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-parent-type"),
        "a shape mismatch between the instance and its schema must not leak a secret nested \
         past the mismatch; report was:\n{report}"
    );
}

#[configuration]
struct WithRedisPasswordOnlyArray {
    #[config(required)]
    redis: Vec<RedisPasswordOnly>,
}

#[test]
fn a_mapping_where_the_schema_expects_a_sequence_does_not_leak_the_secret_past_the_mismatch() {
    // The mirror case: `redis` is written as a single mapping instead of a sequence of them.
    let err = ConfigParser::<WithRedisPasswordOnlyArray>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
redis:
  password: hunter2-array-parent-type
"#,
        )
        .expect_err("redis is a mapping where a sequence was expected");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-array-parent-type"),
        "a shape mismatch between the instance and its schema must not leak a secret nested \
         past the mismatch; report was:\n{report}"
    );
}

#[configuration]
struct Node {
    #[config(required)]
    secret: Redacted<String>,
    child: Option<Box<Node>>,
    pool_size: u32,
}

#[configuration]
struct NodeWrapper {
    #[config(required)]
    node: Node,
}

#[test]
fn a_secret_nested_two_levels_deep_through_a_recursive_type_does_not_leak() {
    // `Node`'s own field `child` schematizes as a `$ref` back to `Node`, wrapped in the `anyOf`
    // that `Option<T>` produces. Walking into `/node/child` re-enters that same `$ref`, so a
    // cycle guard keyed on the reference alone must not mistake this legitimate second level for
    // the infinite `oneOf`/`anyOf` loop it exists to stop.
    let err = ConfigParser::<NodeWrapper>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
node:
  secret: outer-secret
  child:
    secret: INNER-SECRET-LEAK
    pool_size: "nope"
"#,
        )
        .expect_err("pool_size is not a number");

    let report = print_miette(&err);

    assert!(
        !report.contains("INNER-SECRET-LEAK"),
        "a secret nested through a second level of a recursive type must not leak; report \
         was:\n{report}"
    );
    assert!(
        report.contains("[REDACTED]"),
        "the redacted region should still be visible as a placeholder; report was:\n{report}"
    );
}

#[test]
fn custom_validation_message_with_an_env_sourced_secret_is_replaced() {
    // `Redacted<T>`'s own scrubbing withholds the secret from a deserialization error, but a
    // `Validate` impl that formats `unredact()` into its own message bypasses that — and for an
    // env-sourced secret, the *raw* document text is `${env.NAME}`, never the resolved value the
    // message actually quotes.
    let err = common::parse_config_with_vars::<WithCustomValidatorThatQuotesTheSecret>(
        indoc! {r#"
            password: ${env.ENV_SECRET_IN_MESSAGE}
        "#},
        &[("ENV_SECRET_IN_MESSAGE", "hunter2-from-env-in-message")],
    )
    .expect_err("the custom validator always rejects the value");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-from-env-in-message"),
        "a message that quotes an env-sourced secret's expanded value must be replaced; report \
         was:\n{report}"
    );
}

#[configuration]
struct WithSecretAndMissingRequiredField {
    #[config(required)]
    password: Redacted<String>,
    #[config(required)]
    pool_size: u32,
    #[config(required)]
    endpoint: String,
}

#[test]
fn a_required_field_error_at_the_root_still_names_the_missing_field() {
    // A `required` error's own `jsonschema` message names the missing property; it never
    // serializes the document's other fields. Its label, though, resolves to the whole document
    // — the object the property is missing from — which overlaps every secret in the file under
    // the symmetric overlap check the anyOf/oneOf case needs. `required` must not be widened the
    // same way, or the one message that would tell the user which field they forgot gets scrubbed
    // into a useless generic one.
    let err = ConfigParser::<WithSecretAndMissingRequiredField>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
password: hunter2
pool_size: 5
"#,
        )
        .expect_err("endpoint is missing");

    let report = print_miette(&err);

    assert!(
        report.contains("endpoint"),
        "a missing required field must still be named in the report; report was:\n{report}"
    );
    assert!(
        !report.contains("hunter2"),
        "the unrelated secret must still not appear in the report; report was:\n{report}"
    );
}

#[configuration]
struct Inner {
    #[config(required)]
    password: Redacted<String>,
}

#[configuration]
struct WithScalarWhereAnObjectIsExpected {
    #[config(required)]
    inner: Inner,
    #[config(required)]
    pool_size: u32,
}

#[test]
fn an_empty_value_where_an_object_is_expected_does_not_corrupt_the_snippet() {
    // `inner`'s own span, with nothing written after the colon, is zero-length. Blanking a
    // zero-length span still splices `[REDACTED]` into the text at that point, mangling the `inner:`
    // key itself for a value that has nothing in it to blank.
    let err = ConfigParser::<WithScalarWhereAnObjectIsExpected>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
inner:
pool_size: 5
"#,
        )
        .expect_err("inner is null, not an object");

    let report = print_miette(&err);

    assert!(
        report.contains("inner:"),
        "an empty value's key must stay intact in the snippet; report was:\n{report}"
    );
    assert!(
        !report.contains("[REDACTED]"),
        "an empty value has nothing to blank; report was:\n{report}"
    );
}

#[test]
fn a_mistyped_scalar_where_an_object_is_expected_stays_visible() {
    // `inner` is a plain (non-`Redacted`) struct whose only field happens to be a secret. Typing
    // a scalar where the struct was expected is an ordinary mistake, and the scalar itself can't
    // contain the nested `password` field's value — there's nothing under it to blank.
    let err = ConfigParser::<WithScalarWhereAnObjectIsExpected>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
inner: oops-i-typed-a-scalar
pool_size: 5
"#,
        )
        .expect_err("inner is a string, not an object");

    let report = print_miette(&err);

    assert!(
        report.contains("oops-i-typed-a-scalar"),
        "a scalar typed where an object was expected must stay visible, so the user can see \
         their mistake; report was:\n{report}"
    );
}

#[test]
fn a_bare_env_reference_where_an_object_is_expected_keeps_the_variable_name_visible() {
    // Same mismatch, but the scalar is a bare `${env.NAME}` reference rather than a literal. The
    // secret branch a few lines above this one already keeps a bare reference's variable name
    // visible for exactly this reason; this branch must not undo that by blanking the whole thing.
    let err = common::parse_config_with_vars::<WithScalarWhereAnObjectIsExpected>(
        indoc! {r#"
            inner: ${env.SCALAR_MISMATCH_VAR}
            pool_size: 5
        "#},
        &[("SCALAR_MISMATCH_VAR", "irrelevant-value")],
    )
    .expect_err("inner is a string, not an object");

    let report = print_miette(&err);

    assert!(
        report.contains("SCALAR_MISMATCH_VAR"),
        "the env var name must stay visible so the user can tell which variable is at fault; \
         report was:\n{report}"
    );
}

#[test]
fn a_secret_nested_through_a_recursive_root_type_does_not_leak() {
    // A recursive root type refers back to itself with `$ref: "#"`.
    let err = ConfigParser::<Node>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
secret: outer-secret
child:
  secret: INNER-SECRET-ROOT-REF
  pool_size: "nope"
"#,
        )
        .expect_err("pool_size is not a number");

    let report = print_miette(&err);

    assert!(
        !report.contains("INNER-SECRET-ROOT-REF"),
        "a secret reached through a root-level `$ref: \"#\"` must not leak; report was:\n{report}"
    );
}

#[test]
fn a_valueless_secret_key_does_not_corrupt_the_document() {
    // A key written with no value at all is still at a secret schema path, so the walk marks it --
    // but the node it marks is empty, giving a zero-length span. Splicing the placeholder into a
    // `start == end` region inserts it without replacing anything, so it lands against the
    // neighbouring text -- `password[REDACTED]:` -- rewriting the document into something that is
    // no longer the YAML the labels were computed against.
    let err = ConfigParser::<Root>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
redis:
  password:
  pool_size: "not a number"
"#,
        )
        .expect_err("pool_size is not a number");

    let report = print_miette(&err);

    assert!(
        !report.contains("password[REDACTED]"),
        "a valueless secret key must not splice the placeholder into the neighbouring key; report \
         was:\n{report}"
    );
    assert!(
        report.contains("pool_size"),
        "the actual error should still be reported; report was:\n{report}"
    );
}

#[configuration]
struct Credentials {
    #[config(required)]
    password: Redacted<String>,
}

#[configuration]
struct FlattenedRoot {
    #[serde(flatten)]
    credentials: Credentials,
    #[config(required)]
    pool_size: u32,
}

#[test]
fn a_secret_in_a_flattened_struct_does_not_leak() {
    // `#[configuration]` inlines a `#[serde(flatten)]` field's properties into the parent rather
    // than emitting the `allOf` that `schemars` produces on its own, so the secret is reached
    // through plain `properties` and the walk needs no `allOf` arm to find it. This test exists to
    // notice if that ever stops being true: were the schema to grow an `allOf`, the walk would
    // silently stop finding the secret rather than fail loudly.
    let err = ConfigParser::<FlattenedRoot>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
password: hunter2-flattened-secret
pool_size: "not a number"
"#,
        )
        .expect_err("pool_size is not a number");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-flattened-secret"),
        "a secret inlined from a flattened struct must not leak; report was:\n{report}"
    );
    assert!(
        report.contains("[REDACTED]"),
        "the redacted region should still be visible as a placeholder; report was:\n{report}"
    );
}

#[test]
fn a_secret_reached_through_a_yaml_alias_does_not_leak_at_its_anchor() {
    let err = ConfigParser::<Root>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
defaults: &pw ANCHORED-SECRET-VALUE
redis:
  password: *pw
  pool_size: "not a number"
"#,
        )
        .expect_err("pool_size is not a number");

    let report = print_miette(&err);

    assert!(
        !report.contains("ANCHORED-SECRET-VALUE"),
        "a secret declared at an anchor and referenced from a secret field must not leak at the \
         anchor; report was:\n{report}"
    );
}

#[test]
fn a_multibyte_character_in_a_secret_does_not_panic() {
    // `saphyr`'s `Marker::index` counts chars, not bytes. Any non-ASCII character earlier in the
    // document shifts every span that follows, and slicing the source at a shifted offset can land
    // inside a multi-byte character.
    let err = ConfigParser::<Root>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
redis:
  password: "a🔑b"
  pool_size: "not a number"
"#,
        )
        .expect_err("pool_size is not a number");

    let report = print_miette(&err);

    assert!(
        !report.contains('🔑'),
        "the secret must not appear in the report; report was:\n{report}"
    );
}

#[test]
fn a_non_ascii_character_earlier_in_the_document_does_not_shift_the_secret_span() {
    // The accented character in `name` is two bytes but one char, so every span after it is
    // reported one lower than its true byte offset. Blanking then starts one byte early and stops
    // one byte early, leaving the secret's last byte in the document.
    let err = ConfigParser::<RootWithName>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
name: café
redis:
  password: hunter2
  pool_size: "not a number"
"#,
        )
        .expect_err("pool_size is not a number");

    let report = print_miette(&err);

    assert!(
        report.contains("password: [REDACTED]"),
        "the whole secret, and only the secret, should be replaced; report was:\n{report}"
    );
}

#[configuration]
struct RootWithName {
    #[config(required)]
    name: String,
    #[config(required)]
    redis: Redis,
}

/// A custom configuration type whose hand-written schema wraps the secret in `allOf`. The crate
/// documents `Debug + JsonSchema + Deserialize` as all a configuration value needs, so a schema
/// shape the derive macro never emits still reaches the walk.
#[derive(Debug, Clone, serde::Deserialize)]
struct AllOfSecret(#[allow(dead_code)] Redacted<String>);

impl schemars::JsonSchema for AllOfSecret {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("AllOfSecret")
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let inner = <Redacted<String> as schemars::JsonSchema>::json_schema(generator);
        schemars::json_schema!({ "allOf": [inner] })
    }
}

impl apollo_configuration::Validate for AllOfSecret {}

#[configuration]
struct AllOfRoot {
    #[config(required)]
    password: AllOfSecret,
    #[config(required)]
    pool_size: u32,
}

#[test]
fn a_secret_behind_all_of_does_not_leak() {
    let err = ConfigParser::<AllOfRoot>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
password: hunter2-allof-secret
pool_size: "not a number"
"#,
        )
        .expect_err("pool_size is not a number");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-allof-secret"),
        "a secret reached through `allOf` must not leak; report was:\n{report}"
    );
}

/// The same, for `prefixItems` -- the shape `schemars` gives every tuple.
#[derive(Debug, Clone, serde::Deserialize)]
struct PrefixSecret(
    #[allow(dead_code)] String,
    #[allow(dead_code)] Redacted<String>,
);

impl schemars::JsonSchema for PrefixSecret {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("PrefixSecret")
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let name = <String as schemars::JsonSchema>::json_schema(generator);
        let secret = <Redacted<String> as schemars::JsonSchema>::json_schema(generator);
        schemars::json_schema!({ "type": "array", "prefixItems": [name, secret] })
    }
}

impl apollo_configuration::Validate for PrefixSecret {}

#[configuration]
struct PrefixRoot {
    #[config(required)]
    endpoint: PrefixSecret,
    #[config(required)]
    pool_size: u32,
}

#[test]
fn a_secret_behind_prefix_items_does_not_leak() {
    let err = ConfigParser::<PrefixRoot>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
endpoint:
  - primary
  - hunter2-prefix-secret
pool_size: "not a number"
"#,
        )
        .expect_err("pool_size is not a number");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-prefix-secret"),
        "a secret reached through `prefixItems` must not leak; report was:\n{report}"
    );
}

#[configuration]
struct NoteCreds {
    note: Option<String>,
    #[config(required)]
    port: u32,
}

fn require_note(_creds: &Redacted<NoteCreds>, mut errors: ErrorCollector<'_>) {
    errors.nest("note").report_simple("note must not be empty");
}

#[configuration]
struct WithEmptyNestedNote {
    #[config(required, validate = require_note)]
    creds: Redacted<NoteCreds>,
}

#[test]
fn a_message_about_an_empty_field_inside_a_secret_is_kept() {
    // `note` is written with no value, so its span is empty and the text at that span is `""`.
    // `message.contains("")` is true of every message, so the scrub that exists to catch a
    // validator quoting a secret fires on a message that quotes nothing at all.
    let err = ConfigParser::<WithEmptyNestedNote>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(
            r#"
creds:
  note:
  port: 8080
"#,
        )
        .expect_err("the note validator reports");

    let report = print_miette(&err);

    assert!(
        report.contains("note must not be empty"),
        "a message that quotes no secret must survive; report was:\n{report}"
    );
}

#[configuration]
struct Creds {
    #[config(required)]
    user: String,
}

/// A wrapper whose schema delegates through `subschema_for`, so what it returns *is* a `$ref`.
/// `Redacted<T>` then adds its annotation as a sibling of that `$ref` rather than to a schema body.
#[derive(Debug, Clone, serde::Deserialize)]
struct CredsRef(#[allow(dead_code)] Creds);

impl schemars::JsonSchema for CredsRef {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("CredsRef")
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        generator.subschema_for::<Creds>()
    }
}

impl apollo_configuration::Validate for CredsRef {}

#[configuration]
struct WithRefSiblingSecret {
    #[config(required)]
    creds: Redacted<CredsRef>,
}

#[test]
fn a_secret_annotated_beside_a_ref_does_not_leak() {
    let err = ConfigParser::<WithRefSiblingSecret>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(indoc! {r#"
            creds: hunter2-ref-sibling
        "#})
        .expect_err("a scalar is not the object the schema expects");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-ref-sibling"),
        "an `x-apollo-secret` sitting beside a `$ref` must still mark the value secret; report \
         was:\n{report}"
    );
}

#[configuration]
struct WithBlockScalarSecret {
    #[config(required)]
    key: Redacted<String>,
    #[config(required)]
    note: String,
}

#[test]
fn a_block_scalar_secret_keeps_the_document_line_for_line() {
    // A block scalar's span runs to the start of the next token, taking the trailing newlines with
    // it. Replacing all of that with the single-line placeholder removes lines from the redacted
    // copy, so every line and column after the secret is reported against the wrong line.
    let err = ConfigParser::<WithBlockScalarSecret>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(indoc! {r#"
            key: |
              -----BEGIN PRIVATE KEY-----
              AAAA
              -----END PRIVATE KEY-----
            note: hi
            extra: 1
        "#})
        .expect_err("extra is not a known property");

    let report = print_miette(&err);

    assert!(
        !report.contains("BEGIN PRIVATE KEY"),
        "the block scalar's contents must not survive; report was:\n{report}"
    );
    assert!(
        !report.contains("[REDACTED]note"),
        "the placeholder must not swallow the newline before the next key; report was:\n{report}"
    );
    assert!(
        report.contains("[6:1]"),
        "`extra` is on line 6 and must be reported there; report was:\n{report}"
    );
}

#[configuration]
struct WithTooManySecrets {
    #[config(required, length(max = 1))]
    keys: Vec<Redacted<String>>,
}

#[test]
fn a_container_level_error_does_not_serialize_the_secrets_it_holds() {
    // `maxItems` formats the whole array into its own message. The label resolves to the array,
    // which *encloses* the secrets rather than being one, so the containment check says "not
    // secret" and the message is used verbatim -- next to a snippet that correctly shows
    // `[REDACTED]` for each element.
    let err = ConfigParser::<WithTooManySecrets>::builder()
        .add_variables(EnvVariables)
        .build()
        .unwrap()
        .parse_yaml(indoc! {r#"
            keys:
              - hunter2-first
              - hunter2-second
        "#})
        .expect_err("keys has more than one item");

    let report = print_miette(&err);

    assert!(
        !report.contains("hunter2-first") && !report.contains("hunter2-second"),
        "an error about the container must not serialize the secrets inside it; report \
         was:\n{report}"
    );
}

#[configuration]
struct WithSecretCollections {
    #[config(required)]
    tokens: Vec<Redacted<String>>,
    #[config(required)]
    credentials: HashMap<String, Redacted<String>>,
}

#[test]
fn a_scalar_where_a_collection_of_secrets_is_expected_does_not_leak() {
    // The schema marks only the items as secret, but a scalar written in the collection's place
    // is most likely the secret itself.
    let parser = ConfigParser::<WithSecretCollections>::builder()
        .build()
        .unwrap();
    for text in [
        "tokens: !!int hunter2\ncredentials: {}\n",
        "tokens: hunter2\ncredentials: {}\n",
        "tokens: []\ncredentials: !!int hunter2\n",
        "tokens: []\ncredentials: hunter2\n",
    ] {
        let err = parser
            .parse_yaml(text)
            .expect_err("a scalar is not a collection");
        let report = print_miette(&err);
        assert!(
            !err.to_string().contains("hunter2") && !report.contains("hunter2"),
            "{text:?}: the secret must not appear in the message or the snippet; report \
             was:\n{report}"
        );
        assert!(
            report.contains("[REDACTED]"),
            "{text:?}: report was:\n{report}"
        );
    }
}

#[configuration]
struct WithPublicList {
    #[config(required)]
    tags: Vec<String>,
}

#[test]
fn a_scalar_where_a_public_list_is_expected_keeps_its_message() {
    let err = ConfigParser::<WithPublicList>::builder()
        .build()
        .unwrap()
        .parse_yaml("tags: !!int not-a-number\n")
        .expect_err("the tag does not match the value");
    assert_eq!(
        err.to_string(),
        r#"tags: invalid value: string "not-a-number", expected an integer at line 1 column 7"#
    );
}

#[configuration]
#[serde(untagged)]
enum OneOrMany {
    #[config(default)]
    One(String),
    Many(Vec<Redacted<String>>),
}

#[configuration]
struct WithOneOrMany {
    #[config(required)]
    v: OneOrMany,
    #[config(required)]
    outer: u32,
}

#[test]
fn a_scalar_another_alternative_accepts_stays_visible() {
    // `Many` holds secrets, but `One` accepts the scalar, so it is most likely a public `One`.
    let parser = ConfigParser::<WithOneOrMany>::builder().build().unwrap();
    let err = parser
        .parse_yaml("v: public-visible\nouter: !!int x\n")
        .expect_err("the tag does not match the value");
    let report = print_miette(&err);
    assert!(
        report.contains("v: public-visible"),
        "report was:\n{report}"
    );

    let err = parser
        .parse_yaml("v: !!int public-visible\nouter: 1\n")
        .expect_err("the tag does not match the value");
    assert_eq!(
        err.to_string(),
        r#"v: invalid value: string "public-visible", expected an integer at line 1 column 4"#
    );

    // A list is still walked as `Many`, so its items stay hidden.
    let err = parser
        .parse_yaml("v: [hunter2]\nouter: !!int x\n")
        .expect_err("the tag does not match the value");
    let report = print_miette(&err);
    assert!(!report.contains("hunter2"), "report was:\n{report}");
}

#[configuration]
enum Mode {
    #[config(default)]
    Off,
    All,
}

#[configuration]
#[serde(untagged)]
enum Tokens {
    #[config(default)]
    Mode(Mode),
    List(Vec<Redacted<String>>),
}

#[configuration]
struct WithTokens {
    #[config(required)]
    tokens: Tokens,
    #[config(required)]
    outer: u32,
}

#[configuration]
#[serde(untagged)]
enum Keys {
    #[config(default)]
    Enabled(bool),
    List(Vec<Redacted<String>>),
}

#[configuration]
struct WithKeys {
    #[config(required)]
    keys: Keys,
    #[config(required)]
    outer: u32,
}

#[test]
fn a_scalar_no_alternative_accepts_is_walked_as_a_collection_of_secrets() {
    // `Mode` accepts only its listed values and `Enabled` only a boolean, so `hunter2` is most
    // likely a secret `List` item.
    let tokens = ConfigParser::<WithTokens>::builder().build().unwrap();
    let keys = ConfigParser::<WithKeys>::builder().build().unwrap();
    let leaks: Vec<String> = [
        "tokens: hunter2\nouter: !!int x\n",
        "tokens: !!int hunter2\nouter: 1\n",
        "tokens: hunter2\nouter: 1\n",
        "keys: hunter2\nouter: !!int x\n",
        "keys: !!int hunter2\nouter: 1\n",
        "keys: hunter2\nouter: 1\n",
    ]
    .into_iter()
    .filter_map(|text| {
        let err = if text.starts_with("tokens") {
            tokens.parse_yaml(text).map(drop)
        } else {
            keys.parse_yaml(text).map(drop)
        }
        .expect_err("no alternative accepts the value");
        let report = print_miette(&err);
        (err.to_string().contains("hunter2") || report.contains("hunter2"))
            .then(|| format!("{text:?}: report was:\n{report}"))
    })
    .collect();
    assert!(leaks.is_empty(), "{}", leaks.join("\n"));

    let err = keys
        .parse_yaml("keys: false\nouter: !!int x\n")
        .expect_err("the tag does not match the value");
    let report = print_miette(&err);
    assert!(report.contains("keys: false"), "report was:\n{report}");

    let parser = tokens;
    let err = parser
        .parse_yaml("tokens: off\nouter: !!int x\n")
        .expect_err("the tag does not match the value");
    let report = print_miette(&err);
    assert!(report.contains("tokens: off"), "report was:\n{report}");

    let err = parser
        .parse_yaml("tokens: !!int off\nouter: 1\n")
        .expect_err("the tag does not match the value");
    assert_eq!(
        err.to_string(),
        r#"tokens: invalid value: string "off", expected an integer at line 1 column 9"#
    );
}
