use jsonschema::paths::LocationSegment;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeclaredKind {
    Integer,
    Number,
    Boolean,
    Unspecified,
    Other,
}

fn kind_of(type_name: &str) -> DeclaredKind {
    match type_name {
        "integer" => DeclaredKind::Integer,
        "number" => DeclaredKind::Number,
        "boolean" => DeclaredKind::Boolean,
        _ => DeclaredKind::Other,
    }
}

// Bound recursive schema references and alternatives.
const MAX_SCHEMA_DEPTH: usize = 16;

fn resolve_ref<'a>(root: &'a Value, mut node: &'a Value) -> &'a Value {
    for _ in 0..MAX_SCHEMA_DEPTH {
        let Some(target) = node
            .get("$ref")
            .and_then(Value::as_str)
            .and_then(|reference| reference.strip_prefix('#'))
            .and_then(|pointer| root.pointer(pointer))
        else {
            return node;
        };
        node = target;
    }
    node
}

fn consensus(mut kinds: impl Iterator<Item = DeclaredKind>) -> DeclaredKind {
    let Some(first) = kinds.next() else {
        return DeclaredKind::Other;
    };
    if first != DeclaredKind::Other && kinds.all(|kind| kind == first) {
        first
    } else {
        DeclaredKind::Other
    }
}

// An annotation-only `allOf` member adds no type constraint. Unsupported or conflicting
// declarations still prevent coercion.
fn agreement(kinds: impl Iterator<Item = DeclaredKind>) -> DeclaredKind {
    let mut agreed = None;
    for kind in kinds.filter(|kind| *kind != DeclaredKind::Unspecified) {
        match agreed {
            Some(existing) if existing != kind => return DeclaredKind::Other,
            _ => agreed = Some(kind),
        }
    }
    agreed.unwrap_or(DeclaredKind::Unspecified)
}

// None excludes an alternative; Unspecified contributes no type constraint; Other prevents coercion.
fn kind_at(
    root: &Value,
    node: &Value,
    path: &[LocationSegment<'_>],
    depth: usize,
) -> Option<DeclaredKind> {
    let node = resolve_ref(root, node);
    if node == &Value::Bool(false) || node.get("type").and_then(Value::as_str) == Some("null") {
        return None;
    }
    if let Some((segment, remaining)) = path.split_first() {
        if let Some(kind) = node.get("type").and_then(Value::as_str) {
            let matches_container = match segment {
                LocationSegment::Property(_) => kind == "object",
                LocationSegment::Index(_) => kind == "array",
            };
            if !matches_container {
                return None;
            }
        }
        let child = match segment {
            LocationSegment::Property(name) => node
                .get("properties")
                .and_then(|properties| properties.get(name.as_ref()))
                .or_else(|| {
                    if node.get("patternProperties").is_some() {
                        None
                    } else {
                        node.get("additionalProperties")
                    }
                }),
            LocationSegment::Index(index) => node
                .get("prefixItems")
                .and_then(|items| items.get(*index))
                .or_else(|| match node.get("items") {
                    Some(Value::Array(items)) => {
                        items.get(*index).or_else(|| node.get("additionalItems"))
                    }
                    items => items,
                }),
        };
        if let Some(child) = child {
            return kind_at(root, child, remaining, MAX_SCHEMA_DEPTH);
        }
    } else if let Some(types) = node.get("type") {
        return Some(match types {
            Value::String(name) => kind_of(name),
            Value::Array(names) => consensus(
                names
                    .iter()
                    .filter(|name| name.as_str() != Some("null"))
                    .map(|name| name.as_str().map(kind_of).unwrap_or(DeclaredKind::Other)),
            ),
            _ => DeclaredKind::Other,
        });
    }
    if depth == 0 {
        return Some(DeclaredKind::Other);
    }
    // Sibling `allOf`, `anyOf` and `oneOf` keywords all constrain the same value.
    //
    // Draft 7 ignores keywords beside `$ref`, so a generator targeting it wraps the reference
    // in `allOf` to keep a description or default. References in such a schema mostly arrive
    // wrapped, and ignoring `allOf` leaves them with no declared type.
    let mut candidates = Vec::new();
    if let Some(Value::Array(members)) = node.get("allOf") {
        let mut kinds = Vec::with_capacity(members.len());
        for member in members {
            // An excluded member makes the whole intersection ineligible.
            kinds.push(kind_at(root, member, path, depth - 1)?);
        }
        candidates.push(agreement(kinds.into_iter()));
    }
    for combinator in ["anyOf", "oneOf"] {
        if let Some(Value::Array(alternatives)) = node.get(combinator) {
            candidates.push(consensus(
                alternatives
                    .iter()
                    .filter_map(|alternative| kind_at(root, alternative, path, depth - 1)),
            ));
        }
    }
    Some(agreement(candidates.into_iter()))
}

fn is_whole_expansion(original: &str) -> bool {
    original.starts_with("${") && original.find('}') == Some(original.len() - 1)
}

fn parse_integer(value: &str) -> Option<serde_json::Number> {
    if let Ok(int) = value.parse::<i64>() {
        return Some(int.into());
    }
    value.parse::<u64>().ok().map(Into::into)
}

fn parse_number(value: &str) -> Option<serde_json::Number> {
    if let Some(int) = parse_integer(value) {
        return Some(int);
    }
    value
        .parse::<f64>()
        .ok()
        .filter(|float| float.is_finite())
        .and_then(serde_json::Number::from_f64)
}

pub(super) fn coerce(
    original: &str,
    expanded: String,
    schema: &serde_json::Value,
    path: &[LocationSegment<'_>],
    span: miette::SourceSpan,
) -> Result<serde_json::Value, crate::errors::ExpandErrorKind> {
    use crate::errors::ExpandErrorKind;
    use serde_json::Value;

    if !is_whole_expansion(original) {
        return Ok(Value::String(expanded));
    }
    match kind_at(schema, schema, path, MAX_SCHEMA_DEPTH).unwrap_or(DeclaredKind::Other) {
        DeclaredKind::Integer => {
            parse_integer(&expanded)
                .map(Value::Number)
                .ok_or(ExpandErrorKind::NotANumber {
                    span,
                    declared: "an integer",
                })
        }
        DeclaredKind::Number => {
            parse_number(&expanded)
                .map(Value::Number)
                .ok_or(ExpandErrorKind::NotANumber {
                    span,
                    declared: "a number",
                })
        }
        DeclaredKind::Boolean => expanded
            .parse::<bool>()
            .map(Value::Bool)
            .map_err(|_| ExpandErrorKind::NotABoolean { span }),
        DeclaredKind::Other | DeclaredKind::Unspecified => Ok(Value::String(expanded)),
    }
}

#[cfg(test)]
mod tests;
