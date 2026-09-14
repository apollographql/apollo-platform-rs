//! Following a schema's `$ref` to the node it names.

use serde_json::Value;

/// Follow `schema`'s `$ref` by one hop, if it has one that resolves.
///
/// The schema's `$ref` must begin with `#`. The remaining text is a JSON Pointer into
/// `root_schema`; an empty pointer selects the root. Returns `None` for an absent,
/// non-string, external, or unresolved reference.
pub(crate) fn follow_ref_once<'a>(root_schema: &'a Value, schema: &'a Value) -> Option<&'a Value> {
    schema
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|reference| reference.strip_prefix('#'))
        .and_then(|pointer| root_schema.pointer(pointer))
}
