use std::collections::BTreeMap;

use serde::Deserialize;

use crate::{Document, DocumentBuilder, JsonError, from_document, from_slice, from_str};

fn parse(input: &str) -> Document {
    Document::parse(input.as_bytes().to_vec()).expect("test input parses")
}

#[test]
fn scalars_deserialize() {
    assert!(from_str::<bool>("true").unwrap());
    assert_eq!(from_str::<u8>("7").unwrap(), 7);
    assert_eq!(from_str::<i32>("-42").unwrap(), -42);
    assert_eq!(from_str::<u64>("18446744073709551615").unwrap(), u64::MAX);
    assert_eq!(from_str::<i64>("-9223372036854775808").unwrap(), i64::MIN);
    assert_eq!(from_str::<f64>("1.5e3").unwrap(), 1500.0);
    assert_eq!(from_str::<f32>("0.25").unwrap(), 0.25);
    assert_eq!(from_str::<char>("\"x\"").unwrap(), 'x');
    assert_eq!(from_str::<String>("\"hi\"").unwrap(), "hi");
    from_str::<()>("null").unwrap();
}

#[test]
fn integers_narrow_through_the_visitor() {
    let error = from_str::<u8>("300").unwrap_err();
    assert!(error.to_string().contains("invalid value"), "{error}");
    let error = from_str::<u32>("-1").unwrap_err();
    assert!(error.to_string().contains("invalid value"), "{error}");
    // A float literal is an invalid type for an integer, not out of range.
    let error = from_str::<i64>("1.0").unwrap_err();
    assert!(error.to_string().contains("invalid type"), "{error}");
}

#[test]
fn oversized_integers_fall_back_to_f64() {
    // One past u64::MAX: deserialize_any and f64 both read it as a float.
    assert_eq!(
        from_str::<f64>("18446744073709551616").unwrap(),
        1.8446744073709552e19
    );
    let error = from_str::<u64>("18446744073709551616").unwrap_err();
    assert!(error.to_string().contains("invalid type"), "{error}");
}

#[test]
fn explicit_128_bit_integers_parse_the_full_literal() {
    assert_eq!(
        from_str::<u128>("340282366920938463463374607431768211455").unwrap(),
        u128::MAX
    );
    assert_eq!(
        from_str::<i128>("-170141183460469231731687303715884105728").unwrap(),
        i128::MIN
    );
    let error = from_str::<u128>("-1").unwrap_err();
    assert!(error.to_string().contains("number out of range"), "{error}");
}

#[test]
fn overflowing_float_literals_error() {
    let error = from_str::<f64>("1e999").unwrap_err();
    assert!(error.to_string().contains("number out of range"), "{error}");
    let error = from_str::<f32>("1e39").unwrap_err();
    assert!(error.to_string().contains("number out of range"), "{error}");
}

#[test]
fn escape_free_strings_borrow_the_arena() {
    #[derive(Deserialize)]
    struct Borrowing<'a> {
        name: &'a str,
    }

    let doc = parse(r#"{"name":"ada"}"#);
    let borrowing: Borrowing<'_> = from_document(&doc).unwrap();
    assert_eq!(borrowing.name, "ada");
    let input_range = doc.arena.input().as_ptr_range();
    assert!(
        input_range.contains(&borrowing.name.as_ptr()),
        "escape-free string should point into the document input"
    );
}

#[test]
fn escaped_strings_unescape_into_owned_text() {
    let doc = parse(r#"{"name":"a\nda"}"#);
    let map: BTreeMap<String, String> = from_document(&doc).unwrap();
    assert_eq!(map["name"], "a\nda");
}

#[test]
fn structs_deserialize_with_nesting_options_and_ignored_fields() {
    #[derive(Deserialize, Debug, PartialEq)]
    struct User {
        id: u64,
        name: String,
        nickname: Option<String>,
        tags: Vec<String>,
        address: Address,
    }

    #[derive(Deserialize, Debug, PartialEq)]
    struct Address {
        city: String,
    }

    let user: User = from_str(
        r#"{
            "id": 7,
            "name": "ada",
            "nickname": null,
            "tags": ["a", "b"],
            "ignored": {"deep": [1, 2, {"x": null}]},
            "address": {"city": "London"}
        }"#,
    )
    .unwrap();
    assert_eq!(
        user,
        User {
            id: 7,
            name: "ada".into(),
            nickname: None,
            tags: vec!["a".into(), "b".into()],
            address: Address {
                city: "London".into()
            },
        }
    );
}

#[test]
fn missing_field_reports_the_field_name() {
    #[derive(Deserialize, Debug)]
    struct User {
        #[expect(dead_code)]
        id: u64,
    }

    let error = from_str::<User>("{}").unwrap_err();
    assert!(error.to_string().contains("missing field `id`"), "{error}");
}

#[test]
fn tuples_enforce_length() {
    assert_eq!(from_str::<(u8, bool)>("[1,true]").unwrap(), (1, true));
    let error = from_str::<(u8, bool)>("[1,true,3]").unwrap_err();
    assert!(
        error.to_string().contains("fewer elements in array"),
        "{error}"
    );
    assert!(from_str::<(u8, bool)>("[1]").is_err());
}

#[test]
fn map_keys_coerce_numbers_and_bools() {
    let by_int: BTreeMap<i32, String> = from_str(r#"{"-3":"a","10":"b"}"#).unwrap();
    assert_eq!(by_int[&-3], "a");
    assert_eq!(by_int[&10], "b");

    let by_u128: BTreeMap<u128, bool> =
        from_str(r#"{"340282366920938463463374607431768211455":true}"#).unwrap();
    assert!(by_u128[&u128::MAX]);

    let by_bool: BTreeMap<bool, u8> = from_str(r#"{"true":1,"false":0}"#).unwrap();
    assert_eq!(by_bool[&true], 1);

    let error = from_str::<BTreeMap<u32, String>>(r#"{"nope":"a"}"#).unwrap_err();
    assert!(
        error.to_string().contains("expected numeric key"),
        "{error}"
    );
    // Keys must spell a complete JSON number, exactly as serde_json requires.
    assert!(from_str::<BTreeMap<u32, String>>(r#"{"1 ":"a"}"#).is_err());
    assert!(from_str::<BTreeMap<u32, String>>(r#"{"+1":"a"}"#).is_err());
}

#[derive(Deserialize, Debug, PartialEq)]
enum External {
    Unit,
    Newtype(u32),
    Tuple(u32, bool),
    Struct { x: u32 },
}

#[test]
fn externally_tagged_enums_cover_all_variant_shapes() {
    assert_eq!(from_str::<External>(r#""Unit""#).unwrap(), External::Unit);
    assert_eq!(
        from_str::<External>(r#"{"Unit":null}"#).unwrap(),
        External::Unit
    );
    assert_eq!(
        from_str::<External>(r#"{"Newtype":7}"#).unwrap(),
        External::Newtype(7)
    );
    assert_eq!(
        from_str::<External>(r#"{"Tuple":[7,true]}"#).unwrap(),
        External::Tuple(7, true)
    );
    assert_eq!(
        from_str::<External>(r#"{"Struct":{"x":7}}"#).unwrap(),
        External::Struct { x: 7 }
    );
    let error = from_str::<External>(r#"{"Newtype":7,"Tuple":[]}"#).unwrap_err();
    assert!(
        error.to_string().contains("map with a single key"),
        "{error}"
    );
}

#[test]
fn internally_tagged_enums_deserialize() {
    #[derive(Deserialize, Debug, PartialEq)]
    #[serde(tag = "kind")]
    enum Internal {
        A { x: u32 },
        B { y: String },
    }

    assert_eq!(
        from_str::<Internal>(r#"{"kind":"A","x":7}"#).unwrap(),
        Internal::A { x: 7 }
    );
    assert_eq!(
        from_str::<Internal>(r#"{"y":"hi","kind":"B"}"#).unwrap(),
        Internal::B { y: "hi".into() }
    );
}

#[test]
fn adjacently_tagged_enums_deserialize() {
    #[derive(Deserialize, Debug, PartialEq)]
    #[serde(tag = "t", content = "c")]
    enum Adjacent {
        A(u32),
        B { y: bool },
    }

    assert_eq!(
        from_str::<Adjacent>(r#"{"t":"A","c":7}"#).unwrap(),
        Adjacent::A(7)
    );
    assert_eq!(
        from_str::<Adjacent>(r#"{"t":"B","c":{"y":true}}"#).unwrap(),
        Adjacent::B { y: true }
    );
}

#[test]
fn untagged_enums_deserialize() {
    #[derive(Deserialize, Debug, PartialEq)]
    #[serde(untagged)]
    enum Untagged {
        Pair { x: u32, y: u32 },
        Text(String),
        Number(f64),
    }

    assert_eq!(
        from_str::<Untagged>(r#"{"x":1,"y":2}"#).unwrap(),
        Untagged::Pair { x: 1, y: 2 }
    );
    assert_eq!(
        from_str::<Untagged>(r#""hi""#).unwrap(),
        Untagged::Text("hi".into())
    );
    assert_eq!(from_str::<Untagged>("1.5").unwrap(), Untagged::Number(1.5));
}

#[test]
fn flattened_fields_buffer_through_deserialize_any() {
    #[derive(Deserialize, Debug, PartialEq)]
    struct Outer {
        id: u64,
        #[serde(flatten)]
        rest: BTreeMap<String, u32>,
    }

    let outer: Outer = from_str(r#"{"id":1,"a":2,"b":3}"#).unwrap();
    assert_eq!(outer.id, 1);
    assert_eq!(outer.rest["a"], 2);
    assert_eq!(outer.rest["b"], 3);
}

#[test]
fn invalid_type_errors_carry_expected_found_and_offset() {
    let error = from_str::<u32>(r#""seven""#).unwrap_err();
    let message = error.to_string();
    assert!(
        message.contains(r#"invalid type: string "seven", expected u32"#),
        "{message}"
    );
    assert!(message.contains("at byte offset 1"), "{message}");

    #[derive(Deserialize, Debug)]
    struct User {
        #[expect(dead_code)]
        id: u64,
    }
    let error = from_str::<User>(r#"{"id":true}"#).unwrap_err();
    assert!(
        error.to_string().contains("invalid type: boolean `true`"),
        "{error}"
    );
}

#[test]
fn deserialization_errors_are_the_json_error_type() {
    let error = from_str::<u32>("true").unwrap_err();
    assert!(
        matches!(error, JsonError::Deserialization { .. }),
        "{error}"
    );
}

#[test]
fn compositions_deeper_than_the_parse_cap_error_instead_of_recursing() {
    // Parsing already rejects deep nesting, so build the depth by composing
    // documents: each round wraps the previous root one level deeper.
    let mut doc = parse("[]");
    for _ in 0..200 {
        let mut builder = DocumentBuilder::new();
        builder.set("inner", doc.root_handle()).unwrap();
        doc = builder.seal();
    }
    let error = from_document::<serde_json::Value>(&doc).unwrap_err();
    assert!(
        matches!(error, JsonError::DepthLimitExceeded { .. }),
        "{error}"
    );
}

#[test]
fn from_value_deserializes_a_subtree_handle() {
    let doc = parse(r#"{"user":{"id":7}}"#);
    let user = doc.root_handle().get("user").unwrap();
    let by_key: BTreeMap<String, u64> = crate::from_value(&user).unwrap();
    assert_eq!(by_key["id"], 7);
}

#[test]
fn from_slice_and_from_str_parse_then_deserialize() {
    assert_eq!(from_slice::<Vec<u8>>(b"[1,2,3]").unwrap(), vec![1, 2, 3]);
    let error = from_str::<Vec<u8>>("[1,").unwrap_err();
    assert!(matches!(error, JsonError::Syntax { .. }), "{error}");
}

#[test]
fn shared_subtrees_deserialize_across_arenas() {
    // A composition whose children live in two other arenas deserializes
    // transparently, including borrowed strings from the foreign inputs.
    let a = parse(r#"{"user":{"id":7,"name":"ada"}}"#);
    let b = parse(r#"{"labels":["x","y"]}"#);
    let mut builder = DocumentBuilder::new();
    builder
        .set("user", a.root_handle().get("user").unwrap())
        .unwrap();
    builder
        .set("labels", b.root_handle().get("labels").unwrap())
        .unwrap();
    let composed = builder.seal();
    drop((a, b));

    #[derive(Deserialize, Debug, PartialEq)]
    struct Composed<'a> {
        #[serde(borrow)]
        user: User<'a>,
        #[serde(borrow)]
        labels: Vec<&'a str>,
    }
    #[derive(Deserialize, Debug, PartialEq)]
    struct User<'a> {
        id: u64,
        name: &'a str,
    }

    let composed_value: Composed<'_> = from_document(&composed).unwrap();
    assert_eq!(
        composed_value,
        Composed {
            user: User { id: 7, name: "ada" },
            labels: vec!["x", "y"],
        }
    );
}
