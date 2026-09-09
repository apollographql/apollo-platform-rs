//! The casing tables here restate `serde_derive`'s own, so a divergence shows up as a failing
//! assertion rather than as a diagnostic pointing at the wrong line. The rename tests in
//! `apollo-configuration`'s `validation` suite check the same rules against real serde parsing.

use syn::Attribute;
use syn::parse_quote;

use crate::serde_name::ContainerRenames;
use crate::serde_name::RenameRule;
use crate::serde_name::field_key;
use crate::serde_name::variant_key;

const RULES: [(&str, RenameRule); 8] = [
    ("lowercase", RenameRule::Lower),
    ("UPPERCASE", RenameRule::Upper),
    ("PascalCase", RenameRule::Pascal),
    ("camelCase", RenameRule::Camel),
    ("snake_case", RenameRule::Snake),
    ("SCREAMING_SNAKE_CASE", RenameRule::ScreamingSnake),
    ("kebab-case", RenameRule::Kebab),
    ("SCREAMING-KEBAB-CASE", RenameRule::ScreamingKebab),
];

fn container(attr: Attribute) -> ContainerRenames {
    ContainerRenames::from_attrs(&[attr])
}

#[test]
fn rules_apply_to_a_field() {
    let applied: Vec<_> = RULES
        .iter()
        .map(|(name, rule)| format!("{name} => {}", rule.apply_to_field("max_retry_count")))
        .collect();
    insta::assert_snapshot!(applied.join("\n"), @r"
    lowercase => max_retry_count
    UPPERCASE => MAX_RETRY_COUNT
    PascalCase => MaxRetryCount
    camelCase => maxRetryCount
    snake_case => max_retry_count
    SCREAMING_SNAKE_CASE => MAX_RETRY_COUNT
    kebab-case => max-retry-count
    SCREAMING-KEBAB-CASE => MAX-RETRY-COUNT
    ");
}

#[test]
fn rules_apply_to_a_variant() {
    let applied: Vec<_> = RULES
        .iter()
        .map(|(name, rule)| format!("{name} => {}", rule.apply_to_variant("MaxRetryCount")))
        .collect();
    insta::assert_snapshot!(applied.join("\n"), @r"
    lowercase => maxretrycount
    UPPERCASE => MAXRETRYCOUNT
    PascalCase => MaxRetryCount
    camelCase => maxRetryCount
    snake_case => max_retry_count
    SCREAMING_SNAKE_CASE => MAX_RETRY_COUNT
    kebab-case => max-retry-count
    SCREAMING-KEBAB-CASE => MAX-RETRY-COUNT
    ");
}

#[test]
fn a_field_defaults_to_its_identifier() {
    let ident = parse_quote!(max_retry_count);
    assert_eq!(field_key(&[], &ident, None), "max_retry_count");

    // A struct gets no `rename_all` from this macro, so an identifier serde would read verbatim
    // must not be snake_cased on the way into a diagnostic.
    let ident = parse_quote!(maxAge);
    assert_eq!(field_key(&[], &ident, None), "maxAge");
}

#[test]
fn a_raw_identifier_drops_its_prefix() {
    let ident: syn::Ident = parse_quote!(r#type);
    assert_eq!(field_key(&[], &ident, None), "type");
    assert_eq!(field_key(&[], &ident, Some(RenameRule::Pascal)), "Type");
}

#[test]
fn an_explicit_rename_wins_over_the_container_rule() {
    let ident = parse_quote!(max_retry_count);
    let attrs = vec![parse_quote!(#[serde(rename = "retries")])];
    assert_eq!(
        field_key(&attrs, &ident, Some(RenameRule::Camel)),
        "retries"
    );

    let variant = parse_quote!(MaxRetryCount);
    assert_eq!(
        variant_key(&attrs, &variant, Some(RenameRule::Snake)),
        "retries"
    );
}

#[test]
fn a_split_rename_reads_only_the_deserialize_side() {
    let ident = parse_quote!(nested);
    let attrs =
        vec![parse_quote!(#[serde(rename(deserialize = "read_as", serialize = "written_as"))])];
    assert_eq!(field_key(&attrs, &ident, None), "read_as");
}

#[test]
fn a_serialize_only_rename_leaves_the_key_alone() {
    let ident = parse_quote!(nested);
    let attrs = vec![parse_quote!(#[serde(rename(serialize = "written_as"))])];
    assert_eq!(field_key(&attrs, &ident, None), "nested");
}

#[test]
fn a_rename_is_found_beside_other_serde_entries() {
    let ident = parse_quote!(nested);
    let attrs = vec![
        parse_quote!(#[serde(default, rename = "renamed", skip_serializing_if = "Option::is_none")]),
    ];
    assert_eq!(field_key(&attrs, &ident, None), "renamed");
}

#[test]
fn attributes_that_are_not_serde_are_ignored() {
    let ident = parse_quote!(nested);
    let attrs = vec![
        parse_quote!(#[doc = " a comment mentioning rename"]),
        parse_quote!(#[schemars(rename = "schema_only")]),
        parse_quote!(#[allow(unused)]),
    ];
    assert_eq!(field_key(&attrs, &ident, None), "nested");
}

#[test]
fn container_rules_are_read_from_their_own_keys() {
    let renames = container(parse_quote!(#[serde(rename_all = "camelCase")]));
    assert_eq!(renames.rename_all, Some(RenameRule::Camel));
    assert_eq!(renames.rename_all_fields, None);

    let renames = container(parse_quote!(#[serde(rename_all_fields = "kebab-case")]));
    assert_eq!(renames.rename_all, None);
    assert_eq!(renames.rename_all_fields, Some(RenameRule::Kebab));

    let renames = container(
        parse_quote!(#[serde(deny_unknown_fields, rename_all = "UPPERCASE", rename_all_fields(deserialize = "snake_case"))]),
    );
    assert_eq!(renames.rename_all, Some(RenameRule::Upper));
    assert_eq!(renames.rename_all_fields, Some(RenameRule::Snake));
}

#[test]
fn a_spelling_serde_does_not_accept_is_left_for_serde_to_reject() {
    let renames = container(parse_quote!(#[serde(rename_all = "SpongeBobCase")]));
    assert_eq!(renames.rename_all, None);
}
