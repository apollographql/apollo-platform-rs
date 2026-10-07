//! Whole-value expansion typing across the schema shapes `#[configuration]` generates: the same
//! schema at several document locations, nested optional objects and enums, and every serde enum
//! representation.
//!
//! One rule decides every case. Where every alternative that can hold the value declares the same
//! integer, number or boolean, the text converts. Where the position declares text, or its
//! alternatives disagree, the text stays. Where nothing constrains the position, the text takes its
//! plain YAML reading. So a field one enum variant declares as a number and another as text keeps
//! its text, whatever the tag.
//!
//! Every document uses the same variables, so each expectation reads against one table:
//!
//! | Variable | Value | Read as plain YAML |
//! | --- | --- | --- |
//! | `N` | `42` | integer |
//! | `Z` | `0042` | text |
//! | `T` | `True` | boolean |
//! | `S` | `hello` | text |
//! | `BAD` | `abc` | text |
//! | `BIG` | `9223372036854775809` | integer above `i64::MAX` |
//! | `W` | `300` | integer above `u8::MAX` |
//! | `R` | `0.1` | float |
//! | `K` | `mixed` | text |
//! | `L` | `labels` | text |

use std::collections::HashMap;

use apollo_configuration::ConfigError;
use apollo_configuration::ConfigParser;
use apollo_configuration::Configuration;
use apollo_configuration::configuration;
use apollo_configuration::expansion::MapVariables;
use indoc::indoc;
use miette::Diagnostic as _;

const VARIABLES: &[(&str, &str)] = &[
    ("N", "42"),
    ("Z", "0042"),
    ("T", "True"),
    ("S", "hello"),
    ("BAD", "abc"),
    ("BIG", "9223372036854775809"),
    ("W", "300"),
    ("R", "0.1"),
    ("K", "mixed"),
    ("L", "labels"),
];

fn parser<T: Configuration>() -> ConfigParser<T> {
    ConfigParser::builder()
        .add_variables(MapVariables(
            VARIABLES
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
        ))
        .build()
        .unwrap()
}

fn parse<T: Configuration>(yaml: &str) -> T {
    parser::<T>()
        .parse_yaml(yaml)
        .unwrap_or_else(|error| panic!("{yaml}\nfailed: {error:?}"))
}

/// The line of each expansion error, which must be the line holding the offending reference.
fn expansion_error_lines(error: &ConfigError, yaml: &str) -> Vec<usize> {
    let ConfigError::ExpansionError(expansion) = error else {
        panic!("expected an expansion error, got {error:?}");
    };
    let mut lines: Vec<usize> = expansion
        .related()
        .into_iter()
        .flatten()
        .flat_map(|related| related.labels().into_iter().flatten())
        .map(|label| yaml[..label.offset()].matches('\n').count() + 1)
        .collect();
    lines.sort_unstable();
    lines
}

fn expansion_error_lines_of<T: Configuration + std::fmt::Debug>(yaml: &str) -> Vec<usize> {
    let error = parser::<T>().parse_yaml(yaml).unwrap_err();
    expansion_error_lines(&error, yaml)
}

/// Variants whose fields share names but not types, mix text and numbers, and hold a boolean, a
/// large integer, a nullable number or an untagged union. `first`, `second` and `count` are
/// declared differently by different variants, so they keep their text in every variant; `on` and
/// `value` belong to one variant each, so they convert.
#[configuration]
#[serde(tag = "kind")]
#[derive(PartialEq, Eq)]
enum Tagged {
    #[config(default)]
    Text {
        first: String,
        second: String,
    },
    Number {
        first: u32,
        second: u32,
    },
    Mixed {
        count: u32,
        label: String,
    },
    Labels {
        count: String,
        label: String,
    },
    Flags {
        on: bool,
        name: String,
    },
    Big {
        value: u64,
        label: String,
    },
    Maybe {
        count: Option<u32>,
        label: String,
    },
    Either {
        count: SmallOrText,
        label: String,
    },
}

fn text(first: &str, second: &str) -> Tagged {
    Tagged::Text {
        first: first.into(),
        second: second.into(),
    }
}

fn labels(count: &str, label: &str) -> Tagged {
    Tagged::Labels {
        count: count.into(),
        label: label.into(),
    }
}

#[configuration]
#[derive(PartialEq, Eq)]
struct Choices {
    choices: Vec<Tagged>,
}

/// One element for each variant whose fields no other variant declares differently, with a value
/// of every kind: numbers, text, booleans, leading zeros, large integers and partial substitutions.
const UNCONTESTED: &[&str] = &[
    "{kind: text, first: '${env.N}', second: '${env.Z}'}",
    "{kind: labels, count: '${env.N}', label: 'n-${env.N}'}",
    "{kind: flags, on: '${env.T}', name: '${env.T}'}",
    "{kind: big, value: '${env.BIG}', label: '${env.BIG}'}",
    "{kind: either, count: '${env.W}', label: '${env.N}'}",
];

fn uncontested_expected() -> Vec<Tagged> {
    vec![
        text("42", "0042"),
        labels("42", "n-42"),
        Tagged::Flags {
            on: true,
            name: "True".into(),
        },
        Tagged::Big {
            value: 9_223_372_036_854_775_809,
            label: "9223372036854775809".into(),
        },
        Tagged::Either {
            count: SmallOrText::Text("300".into()),
            label: "42".into(),
        },
    ]
}

fn flags(name: &str) -> Tagged {
    Tagged::Flags {
        on: true,
        name: name.into(),
    }
}

fn choices_document(elements: &[&str]) -> String {
    let mut yaml = String::from("choices:\n");
    for element in elements {
        yaml.push_str("- ");
        yaml.push_str(element);
        yaml.push('\n');
    }
    yaml
}

#[test]
fn separate_list_elements_follow_their_own_variants() {
    let config: Choices = parse(indoc! {"
        choices:
        - kind: text
          first: ${env.N}
          second: ${env.N}
        - kind: labels
          count: ${env.N}
          label: ${env.N}
    "});
    assert_eq!(config.choices, [text("42", "42"), labels("42", "42")]);
}

#[test]
fn every_uncontested_variant_in_one_list_takes_its_own_field_types() {
    let config: Choices = parse(&choices_document(UNCONTESTED));
    assert_eq!(config.choices, uncontested_expected());
}

#[test]
fn list_order_does_not_change_the_result() {
    let reversed: Vec<&str> = UNCONTESTED.iter().rev().copied().collect();
    let config: Choices = parse(&choices_document(&reversed));
    let mut expected = uncontested_expected();
    expected.reverse();
    assert_eq!(config.choices, expected);
}

#[test]
fn field_order_does_not_change_the_result() {
    let config: Choices = parse(&choices_document(&[
        "{name: '${env.N}', on: '${env.T}', kind: flags}",
        "{kind: labels, label: '${env.N}', count: '${env.N}'}",
        "{second: '${env.N}', first: '${env.N}', kind: text}",
    ]));
    assert_eq!(
        config.choices,
        [flags("42"), labels("42", "42"), text("42", "42")]
    );
}

#[configuration]
#[derive(PartialEq, Eq)]
struct ChoiceMap {
    choices: HashMap<String, Tagged>,
}

#[test]
fn map_values_follow_their_own_variants() {
    let config: ChoiceMap = parse(indoc! {"
        choices:
          a: {kind: labels, count: '${env.N}', label: '${env.N}'}
          b: {kind: flags, on: '${env.T}', name: '${env.N}'}
          c: {kind: text, first: '${env.N}', second: '${env.N}'}
    "});
    assert_eq!(
        config.choices,
        HashMap::from([
            ("a".to_owned(), labels("42", "42")),
            ("b".to_owned(), flags("42")),
            ("c".to_owned(), text("42", "42")),
        ])
    );
}

#[configuration]
#[derive(PartialEq, Eq)]
struct Siblings {
    left: Tagged,
    right: Tagged,
}

#[test]
fn sibling_fields_of_one_enum_type_follow_their_own_variants() {
    let config: Siblings = parse(indoc! {"
        left: {kind: labels, count: '${env.N}', label: '${env.N}'}
        right: {kind: flags, on: '${env.T}', name: '${env.N}'}
    "});
    assert_eq!(config.left, labels("42", "42"));
    assert_eq!(config.right, flags("42"));
}

#[configuration]
#[derive(PartialEq, Eq)]
struct Holder {
    choice: Tagged,
    note: String,
}

#[configuration]
#[derive(PartialEq, Eq)]
struct Slot {
    holder: Option<Holder>,
}

#[configuration]
#[derive(PartialEq, Eq)]
struct Slots {
    slots: Vec<Slot>,
}

#[test]
fn a_tagged_enum_inside_an_optional_object_inside_a_list() {
    let config: Slots = parse(indoc! {"
        slots:
        - holder: {note: '${env.N}', choice: {kind: labels, count: '${env.N}', label: '${env.N}'}}
        - holder: null
        - holder: {note: '${env.Z}', choice: {kind: flags, on: '${env.T}', name: '${env.N}'}}
    "});
    assert_eq!(
        config.slots,
        [
            Slot {
                holder: Some(Holder {
                    choice: labels("42", "42"),
                    note: "42".into(),
                }),
            },
            Slot { holder: None },
            Slot {
                holder: Some(Holder {
                    choice: flags("42"),
                    note: "0042".into(),
                }),
            },
        ]
    );
}

#[configuration]
#[serde(tag = "kind")]
#[derive(PartialEq, Eq)]
enum Listed {
    #[config(default)]
    Texts {
        values: Vec<String>,
    },
    Numbers {
        values: Vec<u32>,
    },
}

#[configuration]
#[derive(PartialEq, Eq)]
struct Lists {
    lists: Vec<Listed>,
}

/// `values` is a list of text in one variant and of numbers in the other, so its items keep their
/// text in both: `numbers` is reported by schema validation.
#[test]
fn a_list_inside_a_tagged_variant() {
    let config: Lists = parse(indoc! {"
        lists:
        - {kind: texts, values: ['${env.N}', '${env.Z}', '${env.T}', 'n-${env.N}']}
    "});
    assert_eq!(
        config.lists,
        [Listed::Texts {
            values: vec!["42".into(), "0042".into(), "True".into(), "n-42".into()],
        }]
    );
    assert_schema_error::<Lists>("lists: [{kind: numbers, values: ['${env.N}']}]");
}

#[configuration]
#[serde(untagged)]
#[derive(PartialEq, Eq)]
enum SmallOrText {
    #[config(default)]
    Small(u8),
    Text(String),
}

#[configuration]
#[serde(tag = "kind")]
#[derive(PartialEq, Eq)]
enum Outer {
    #[config(default)]
    Named {
        value: SmallOrText,
        label: String,
    },
    Plain {
        value: u32,
    },
}

#[configuration]
#[derive(PartialEq, Eq)]
struct Outers {
    items: Vec<Outer>,
}

/// `value` is a union of a number and text in `named`, and a number in `plain`. The alternatives
/// disagree, so the text stays: `named` takes its text alternative, and `plain` is reported by
/// schema validation.
#[test]
fn an_untagged_enum_inside_a_tagged_one() {
    let config: Outers = parse(indoc! {"
        items:
        - {kind: named, value: '${env.N}', label: '${env.N}'}
        - {kind: named, value: '${env.W}', label: '${env.S}'}
    "});
    assert_eq!(
        config.items,
        [
            Outer::Named {
                value: SmallOrText::Text("42".into()),
                label: "42".into(),
            },
            Outer::Named {
                value: SmallOrText::Text("300".into()),
                label: "hello".into(),
            },
        ]
    );
    assert_schema_error::<Outers>("items: [{kind: plain, value: '${env.N}'}]");
}

#[configuration]
#[derive(PartialEq, Eq)]
struct Section {
    name: String,
    choice: Option<Tagged>,
}

#[configuration]
#[derive(PartialEq, Eq)]
struct Top {
    section: Option<Section>,
}

#[test]
fn two_levels_of_optional_alternatives() {
    for (yaml, choice) in [
        (
            "section: {name: '${env.N}', choice: {kind: labels, count: '${env.N}', label: '${env.N}'}}",
            Some(labels("42", "42")),
        ),
        (
            "section: {name: '${env.N}', choice: {kind: flags, on: '${env.T}', name: '${env.T}'}}",
            Some(flags("True")),
        ),
        ("section: {name: '${env.N}', choice: null}", None),
    ] {
        let config: Top = parse(yaml);
        assert_eq!(
            config.section,
            Some(Section {
                name: "42".into(),
                choice,
            }),
            "{yaml}"
        );
    }
}

#[configuration]
#[serde(tag = "type", content = "value")]
#[derive(PartialEq, Eq)]
enum Adjacent {
    #[config(default)]
    Text {
        first: String,
        second: String,
    },
    Number {
        first: u32,
        second: u32,
    },
}

#[configuration]
#[derive(PartialEq, Eq)]
struct Adjacents {
    items: Vec<Adjacent>,
}

/// Adjacently tagged variants put their fields under the same `value` key, so `first` is declared
/// as text by one variant and as a number by the other: it keeps its text, and `number` is reported
/// by schema validation.
#[test]
fn adjacently_tagged_variants() {
    let config: Adjacents = parse(indoc! {"
        items:
        - {type: text, value: {first: '${env.N}', second: '${env.N}'}}
    "});
    assert_eq!(
        config.items,
        [Adjacent::Text {
            first: "42".into(),
            second: "42".into(),
        }]
    );
    assert_schema_error::<Adjacents>(
        "items: [{type: number, value: {first: '${env.N}', second: '${env.N}'}}]",
    );
}

#[configuration]
#[derive(PartialEq, Eq)]
enum External {
    #[config(default)]
    Text {
        first: String,
        second: String,
    },
    Number {
        first: u32,
        second: u32,
    },
}

#[configuration]
#[derive(PartialEq, Eq)]
struct Externals {
    items: Vec<External>,
}

/// Externally tagged variants sit under different keys, and each variant forbids the other's key,
/// so only one variant can hold each field and its declared type converts the text.
#[test]
fn externally_tagged_variants() {
    let config: Externals = parse(indoc! {"
        items:
        - {text: {first: '${env.N}', second: '${env.N}'}}
        - {number: {first: '${env.N}', second: '${env.N}'}}
    "});
    assert_eq!(
        config.items,
        [
            External::Text {
                first: "42".into(),
                second: "42".into(),
            },
            External::Number {
                first: 42,
                second: 42,
            },
        ]
    );
}

#[configuration]
#[serde(untagged)]
#[derive(PartialEq, Eq)]
enum Untagged {
    #[config(default)]
    Numbers {
        first: u32,
        second: u32,
    },
    Texts {
        first: String,
        second: String,
    },
}

#[configuration]
#[derive(PartialEq, Eq)]
struct Untaggeds {
    items: Vec<Untagged>,
}

/// Untagged variants declare `first` and `second` as numbers and as text. The alternatives disagree,
/// so the text stays and the text variant matches.
#[test]
fn untagged_variants_that_disagree_keep_the_text() {
    let config: Untaggeds = parse(indoc! {"
        items:
        - {first: '${env.N}', second: '${env.N}'}
        - {first: '${env.S}', second: '${env.N}'}
    "});
    assert_eq!(
        config.items,
        [
            Untagged::Texts {
                first: "42".into(),
                second: "42".into(),
            },
            Untagged::Texts {
                first: "hello".into(),
                second: "42".into(),
            },
        ]
    );
}

#[configuration]
#[derive(PartialEq, Eq)]
struct NumberPair {
    first: u32,
    second: u32,
}

#[configuration]
#[derive(PartialEq, Eq)]
struct Numbers {
    plain: Vec<NumberPair>,
    optional: Vec<Option<NumberPair>>,
    nested: Option<Section>,
}

#[test]
fn invalid_text_in_a_number_field_is_an_expansion_error_on_its_own_line() {
    let yaml = indoc! {"
        plain:
        - {first: '${env.N}', second: '${env.N}'}
        - {first: '${env.N}', second: '${env.BAD}'}
        optional:
        - null
        - {first: '${env.BAD}', second: '${env.N}'}
        nested: {name: x, choice: {kind: maybe, count: '${env.BAD}', label: '${env.N}'}}
    "};
    assert_eq!(expansion_error_lines_of::<Numbers>(yaml), [3, 6]);
}

#[test]
fn leading_zero_and_large_integers_parse_in_number_fields_at_every_depth() {
    #[configuration]
    #[derive(PartialEq, Eq)]
    struct Big {
        value: u64,
    }
    #[configuration]
    #[derive(PartialEq, Eq)]
    struct Deep {
        pairs: Vec<Option<NumberPair>>,
        bigs: Vec<Option<Big>>,
    }
    let config: Deep = parse(indoc! {"
        pairs: [{first: '${env.Z}', second: '${env.N}'}, null]
        bigs: [{value: '${env.BIG}'}]
    "});
    assert_eq!(
        config.pairs,
        [
            Some(NumberPair {
                first: 42,
                second: 42,
            }),
            None,
        ]
    );
    assert_eq!(
        config.bigs,
        [Some(Big {
            value: 9_223_372_036_854_775_809
        })]
    );
}

/// A tag does not choose a field's type. Where another variant declares the field as text, even `42`
/// stays text, and schema validation reports the variant rather than an expansion error naming the
/// field.
#[test]
fn a_number_field_another_variant_declares_as_text_is_reported_by_schema_validation() {
    for yaml in [
        "{kind: number, first: '${env.N}', second: '${env.N}'}",
        "{kind: number, first: '${env.Z}', second: '${env.N}'}",
        "{kind: number, first: '${env.BAD}', second: '${env.N}'}",
        "{kind: mixed, count: '${env.N}', label: '${env.N}'}",
        "{kind: maybe, count: '${env.N}', label: '${env.N}'}",
    ] {
        assert_schema_error::<Tagged>(yaml);
    }
    assert_schema_error::<Top>(
        "section: {name: x, choice: {kind: mixed, count: '${env.N}', label: '${env.N}'}}",
    );
}

fn assert_schema_error<T: Configuration + std::fmt::Debug>(yaml: &str) {
    let error = parser::<T>().parse_yaml(yaml).unwrap_err();
    assert!(
        matches!(error, ConfigError::ValidationError(_)),
        "{yaml}: expected a schema validation error, got {error:?}"
    );
}

#[test]
fn a_value_no_alternative_accepts_is_reported_rather_than_retyped() {
    #[configuration]
    #[serde(untagged)]
    #[derive(PartialEq, Eq)]
    enum SmallOrFlag {
        #[config(default)]
        Small(u8),
        Flag(bool),
    }
    #[configuration]
    #[derive(PartialEq, Eq)]
    struct Holder {
        value: SmallOrFlag,
    }
    let error = parser::<Holder>()
        .parse_yaml("value: ${env.W}")
        .unwrap_err();
    assert!(
        matches!(error, ConfigError::ValidationError(_)),
        "expected a schema validation error, got {error:?}"
    );
}

#[configuration]
#[derive(PartialEq, Eq)]
enum Sampler {
    #[config(default)]
    AlwaysOn,
    AlwaysOff,
}

/// A fraction, whose schema is a plain `number`.
#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize, schemars::JsonSchema)]
#[serde(transparent)]
struct Fraction(f64);

impl apollo_configuration::Validate for Fraction {}

#[configuration]
#[serde(untagged)]
#[derive(PartialEq)]
enum SamplerOption {
    #[config(default)]
    Fraction(Fraction),
    Named(Sampler),
}

#[configuration]
#[serde(untagged)]
#[derive(PartialEq, Eq)]
enum ErrorMode {
    #[config(default)]
    Flag(bool),
    Allow {
        allow: Vec<String>,
        redact: bool,
    },
}

#[configuration]
#[derive(PartialEq)]
struct Telemetry {
    sampler: SamplerOption,
    errors: ErrorMode,
}

/// A number or a named constant, and a boolean or an object, as the Router's samplers and error
/// modes are. An alternative that lists constants the text is not among, or that holds only
/// objects, cannot hold the value, so the remaining alternative's declared type converts it.
#[test]
fn unions_whose_other_alternatives_cannot_hold_the_text_take_the_declared_type() {
    let config: Telemetry = parse("sampler: '${env.R}'\nerrors: '${env.T}'");
    assert_eq!(config.sampler, SamplerOption::Fraction(Fraction(0.1)));
    assert_eq!(config.errors, ErrorMode::Flag(true));

    let named: Telemetry = parse("sampler: always_off\nerrors: false");
    assert_eq!(named.sampler, SamplerOption::Named(Sampler::AlwaysOff));
}

/// An expanded tag keeps its text, since every variant declares `kind` as text. It does not choose
/// the other fields' types, just as a literal tag does not.
#[test]
fn an_expanded_tag_behaves_like_a_literal_one() {
    let config: Tagged = parse("count: ${env.N}\nlabel: ${env.N}\nkind: ${env.L}");
    assert_eq!(config, labels("42", "42"));
    assert_schema_error::<Tagged>("count: ${env.N}\nlabel: ${env.N}\nkind: ${env.K}");
    assert_schema_error::<Tagged>("count: ${env.N}\nlabel: ${env.N}\nkind: mixed");
}

#[test]
fn a_partial_substitution_stays_text_even_in_a_number_field() {
    let yaml = "plain: [{first: 'n-${env.N}', second: '${env.N}'}]\noptional: []";
    let error = parser::<Numbers>().parse_yaml(yaml).unwrap_err();
    assert!(
        matches!(error, ConfigError::ValidationError(_)),
        "expected a schema validation error, got {error:?}"
    );
    let config: Choices =
        parse("choices: [{kind: labels, count: 'n-${env.N}', label: '${env.N}-n'}]");
    assert_eq!(config.choices, [labels("n-42", "42-n")]);
}

/// An element that can never pass does not stop the elements before it from being typed: the only
/// error is the failing element's, on its own line.
#[test]
fn a_failing_element_does_not_stop_its_siblings_from_being_typed() {
    let yaml = indoc! {"
        choices:
        - {kind: labels, count: '${env.N}', label: '${env.N}'}
        - {kind: flags, on: '${env.T}', name: '${env.N}'}
        - {kind: text, first: '${env.N}', second: {nested: '${env.N}'}}
    "};
    let error = parser::<Choices>().parse_yaml(yaml).unwrap_err();
    let ConfigError::ValidationError(validation) = &error else {
        panic!("expected a schema validation error, got {error:?}");
    };
    let lines: Vec<usize> = validation
        .related()
        .into_iter()
        .flatten()
        .flat_map(|related| related.labels().into_iter().flatten())
        .map(|label| yaml[..label.offset()].matches('\n').count() + 1)
        .collect();
    assert_eq!(lines, [4], "{error:?}");
}

#[configuration]
#[serde(tag = "kind")]
#[derive(PartialEq, Eq)]
enum Limit {
    #[config(default)]
    Capped {
        max: Option<u32>,
    },
    Open {
        note: String,
    },
}

#[configuration]
#[derive(PartialEq, Eq)]
struct Limits {
    limits: Vec<Limit>,
}

/// Only `capped` declares `max`, and the other variant forbids it, so the nullable number converts
/// and invalid text there is an expansion error on its own line.
#[test]
fn a_nullable_number_only_one_variant_declares_converts() {
    let config: Limits = parse(indoc! {"
        limits:
        - {kind: capped, max: '${env.Z}'}
        - {kind: open, note: '${env.N}'}
    "});
    assert_eq!(
        config.limits,
        [
            Limit::Capped { max: Some(42) },
            Limit::Open { note: "42".into() },
        ]
    );
    let yaml = "limits:\n- {kind: open, note: x}\n- {kind: capped, max: '${env.BAD}'}";
    assert_eq!(expansion_error_lines_of::<Limits>(yaml), [3]);
}

#[configuration]
#[derive(PartialEq, Eq)]
#[serde(untagged)]
enum NameOrMap {
    #[config(default)]
    Name(String),
    Map(HashMap<String, String>),
}

#[configuration]
#[derive(PartialEq, Eq)]
struct Names {
    names: Vec<NameOrMap>,
}

/// The map alternative accepts an object in place of the text, but neither alternative accepts a
/// number or boolean there, so the text keeps its string reading rather than its YAML one.
#[test]
fn a_string_or_map_union_keeps_text_that_reads_as_a_number_or_boolean() {
    let config: Names = parse(indoc! {"
        names:
        - '${env.N}'
        - '${env.T}'
        - '${env.S}'
        - {port: '${env.N}'}
    "});
    assert_eq!(
        config.names,
        [
            NameOrMap::Name("42".into()),
            NameOrMap::Name("True".into()),
            NameOrMap::Name("hello".into()),
            NameOrMap::Map(HashMap::from([("port".into(), "42".into())])),
        ]
    );
}
