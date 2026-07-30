//! Builder mutation operations: remove, push, explicit set bounds, and
//! non-finite float rejection — including copy-on-write isolation when the
//! mutated document is shared.

use apollo_json::{Document, DocumentBuilder, JsonError, NewValue, PathSegment};

fn parse(json: &str) -> Document {
    Document::parse(json.as_bytes().to_vec()).expect("test document parses")
}

fn text(doc: &Document) -> String {
    doc.to_string()
}

#[test]
fn remove_object_members_and_array_elements() {
    let doc = parse(r#"{"a":1,"b":[10,20,30],"c":{"x":true}}"#);
    let mut builder = DocumentBuilder::from_document(doc);

    assert!(builder.remove_path(&[PathSegment::Key("a")]).unwrap());
    // Array removal shifts later elements left.
    assert!(
        builder
            .remove_path(&[PathSegment::Key("b"), PathSegment::Index(1)])
            .unwrap()
    );
    // Absent targets remove nothing.
    assert!(!builder.remove_path(&[PathSegment::Key("missing")]).unwrap());
    assert!(
        !builder
            .remove_path(&[PathSegment::Key("b"), PathSegment::Index(9)])
            .unwrap()
    );
    assert!(
        !builder
            .remove_path(&[PathSegment::Key("a"), PathSegment::Key("nested")])
            .unwrap(),
        "paths through removed or scalar values resolve to nothing"
    );

    assert_eq!(text(&builder.seal()), r#"{"b":[10,30],"c":{"x":true}}"#);
}

#[test]
fn remove_of_the_root_is_an_error() {
    let mut builder = DocumentBuilder::from_document(parse(r#"{"a":1}"#));
    assert!(matches!(
        builder.remove_path(&[]),
        Err(JsonError::PathNotFound { segment: 0 })
    ));
}

#[test]
fn push_appends_to_arrays_only() {
    let mut builder = DocumentBuilder::from_document(parse(r#"{"tags":["x"],"n":1}"#));
    builder
        .push_path(&[PathSegment::Key("tags")], NewValue::String("y".into()))
        .unwrap();
    builder
        .push_path(&[PathSegment::Key("tags")], NewValue::Null)
        .unwrap();
    assert!(matches!(
        builder.push_path(&[PathSegment::Key("n")], NewValue::Null),
        Err(JsonError::PathNotFound { .. })
    ));
    assert!(matches!(
        builder.push_path(&[PathSegment::Key("missing")], NewValue::Null),
        Err(JsonError::PathNotFound { .. })
    ));
    assert_eq!(text(&builder.seal()), r#"{"tags":["x","y",null],"n":1}"#);
}

/// `set` past the end of an array is an error; exactly at the end appends.
#[test]
fn set_beyond_array_length_is_an_error() {
    let mut builder = DocumentBuilder::from_document(parse(r#"{"items":[1]}"#));
    builder
        .set_path(
            &[PathSegment::Key("items"), PathSegment::Index(1)],
            NewValue::Int(2),
        )
        .unwrap();
    assert!(matches!(
        builder.set_path(
            &[PathSegment::Key("items"), PathSegment::Index(5)],
            NewValue::Int(9),
        ),
        Err(JsonError::PathNotFound { segment: 1 })
    ));
    assert_eq!(text(&builder.seal()), r#"{"items":[1,2]}"#);
}

#[test]
fn non_finite_floats_are_rejected() {
    let mut builder = DocumentBuilder::new();
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(matches!(
            builder.set_path(&[PathSegment::Key("x")], NewValue::Float(bad)),
            Err(JsonError::NonFiniteNumber)
        ));
        // Path errors take precedence: the array must exist first.
        assert!(matches!(
            builder.push_path(&[PathSegment::Key("missing")], NewValue::Float(bad)),
            Err(JsonError::PathNotFound { .. })
        ));
    }
    builder
        .set_path(&[PathSegment::Key("x")], NewValue::Float(1.5))
        .unwrap();
    assert_eq!(text(&builder.seal()), r#"{"x":1.5}"#);
}

/// Removing and pushing on a shared document copies on write: the original
/// never observes the mutation.
#[test]
fn remove_and_push_isolate_from_shared_documents() {
    let original = parse(r#"{"keep":{"a":1,"b":2},"list":[1,2,3]}"#);
    let before = text(&original);

    let mut builder = DocumentBuilder::from_document(original.clone());
    builder
        .remove_path(&[PathSegment::Key("keep"), PathSegment::Key("a")])
        .unwrap();
    builder
        .remove_path(&[PathSegment::Key("list"), PathSegment::Index(0)])
        .unwrap();
    builder
        .push_path(&[PathSegment::Key("list")], NewValue::Int(4))
        .unwrap();
    let mutated = builder.seal();

    assert_eq!(text(&mutated), r#"{"keep":{"b":2},"list":[2,3,4]}"#);
    assert_eq!(text(&original), before, "the shared original is untouched");
}

/// Merge output interacts with removal: members merged in from another
/// document can be removed, and the source document is unaffected.
#[test]
fn remove_after_merge_leaves_the_source_untouched() {
    let base = parse(r#"{"data":{"a":1}}"#);
    let patch = parse(r#"{"data":{"b":{"x":1,"y":2}}}"#);
    let before = text(&patch);

    let mut builder = DocumentBuilder::from_document(base);
    builder.merge(&patch);
    assert!(
        builder
            .remove_path(&[
                PathSegment::Key("data"),
                PathSegment::Key("b"),
                PathSegment::Key("x"),
            ])
            .unwrap()
    );
    let merged = builder.seal();

    assert_eq!(text(&merged), r#"{"data":{"a":1,"b":{"y":2}}}"#);
    assert_eq!(text(&patch), before, "the merged-in source is untouched");
}
