use crate::{Document, DocumentBuilder};

fn parse(input: &str) -> Document {
    Document::parse(input.as_bytes().to_vec()).expect("test input parses")
}

#[test]
fn documents_serialize_through_serde_preserving_key_order() {
    let doc = parse(r#"{"b":1,"a":[true,null,"x"],"nested":{"k":"v"}}"#);
    assert_eq!(
        serde_json::to_string(&doc).unwrap(),
        r#"{"b":1,"a":[true,null,"x"],"nested":{"k":"v"}}"#
    );
}

#[test]
fn numbers_normalize_at_serde_json_widths() {
    // Raw literal spellings cannot cross serde's data model: integers stay
    // integers at 64 bits, everything else re-formats as f64.
    let doc = parse(r#"[7,-3,1.50e2,18446744073709551615,18446744073709551616]"#);
    assert_eq!(
        serde_json::to_string(&doc).unwrap(),
        "[7,-3,150.0,18446744073709551615,1.8446744073709552e+19]"
    );
}

#[test]
fn strings_serialize_unescaped() {
    // The original escape spelling is decoded; the target serializer applies
    // its own escaping rules.
    let doc = parse(r#"{"s":"AA","t":"line\nbreak"}"#);
    assert_eq!(
        serde_json::to_string(&doc).unwrap(),
        r#"{"s":"AA","t":"line\nbreak"}"#
    );
}

#[test]
fn value_and_value_ref_serialize_the_subtree() {
    let doc = parse(r#"{"user":{"id":7}}"#);
    let user = doc.root_handle().get("user").unwrap();
    assert_eq!(serde_json::to_string(&user).unwrap(), r#"{"id":7}"#);
    assert_eq!(
        serde_json::to_string(&doc.root().get("user").unwrap()).unwrap(),
        r#"{"id":7}"#
    );
}

#[test]
fn shared_subtrees_serialize_across_arenas() {
    let a = parse(r#"{"user":{"id":7}}"#);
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

    assert_eq!(
        serde_json::to_value(&composed).unwrap(),
        serde_json::json!({"user":{"id":7},"labels":["x","y"]})
    );
}

#[test]
fn overflowing_number_literals_error() {
    let doc = parse("[1e999]");
    let error = serde_json::to_string(&doc).unwrap_err();
    assert!(error.to_string().contains("number out of range"), "{error}");
}

#[test]
fn compositions_deeper_than_the_parse_cap_error_instead_of_recursing() {
    let mut doc = parse("[]");
    for _ in 0..200 {
        let mut builder = DocumentBuilder::new();
        builder.set("inner", doc.root_handle()).unwrap();
        doc = builder.seal();
    }
    let error = serde_json::to_string(&doc).unwrap_err();
    assert!(
        error.to_string().contains("nesting depth exceeds"),
        "{error}"
    );
}
