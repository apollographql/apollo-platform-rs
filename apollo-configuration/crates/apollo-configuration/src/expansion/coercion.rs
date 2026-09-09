use jsonschema::paths::Location;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeclaredKind {
    Integer,
    Number,
    Boolean,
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

fn resolve_ref<'a>(
    root: &'a serde_json::Value,
    mut node: &'a serde_json::Value,
) -> &'a serde_json::Value {
    for _ in 0..MAX_SCHEMA_DEPTH {
        let Some(pointer) = node
            .get("$ref")
            .and_then(|r| r.as_str())
            .and_then(|r| r.strip_prefix('#'))
        else {
            return node;
        };
        let Some(target) = root.pointer(pointer) else {
            return node;
        };
        node = target;
    }
    node
}

fn excludes_location(
    node: &serde_json::Value,
    segment: &jsonschema::paths::LocationSegment<'_>,
) -> bool {
    if node == &serde_json::Value::Bool(false) {
        return true;
    }
    if let Some(kind) = node.get("type").and_then(serde_json::Value::as_str)
        && !matches!(kind, "object" | "array")
    {
        return true;
    }
    match segment {
        jsonschema::paths::LocationSegment::Property(name) => {
            node.get("additionalProperties") == Some(&serde_json::Value::Bool(false))
                && node
                    .get("properties")
                    .and_then(|p| p.get(name.as_ref()))
                    .is_none()
                && node.get("patternProperties").is_none()
        }
        jsonschema::paths::LocationSegment::Index(_) => false,
    }
}

fn step_into<'a>(
    root: &'a serde_json::Value,
    node: &'a serde_json::Value,
    segment: &jsonschema::paths::LocationSegment<'_>,
    depth: usize,
) -> Option<&'a serde_json::Value> {
    // A map-shaped container (`HashMap<String, V>`) has no fixed property list; schemars
    // describes its value type via `additionalProperties` instead.
    let map_value = || {
        node.get("additionalProperties")
            .filter(|schema| schema.is_object())
    };
    let direct = match segment {
        jsonschema::paths::LocationSegment::Property(name) => node
            .get("properties")
            .and_then(|properties| properties.get(name.as_ref()))
            .or_else(map_value),
        // `Location` re-derives a segment's kind from its text, so an all-digit map key arrives
        // here as an index. Fall back to the map value schema for it: a real array element would
        // have come from a `Value::Array`, whose schema has `items` and no
        // `additionalProperties`.
        jsonschema::paths::LocationSegment::Index(_) => node.get("items").or_else(map_value),
    };
    if let Some(direct) = direct {
        return Some(resolve_ref(root, direct));
    }
    if depth == 0 {
        return None;
    }

    for combinator in ["anyOf", "oneOf"] {
        let Some(serde_json::Value::Array(alternatives)) = node.get(combinator) else {
            continue;
        };
        let mut result: Option<&serde_json::Value> = None;
        for alternative in alternatives {
            let alternative = resolve_ref(root, alternative);
            let Some(stepped) = step_into(root, alternative, segment, depth - 1) else {
                if excludes_location(alternative, segment) {
                    continue;
                }
                // An unconstrained alternative permits a string at this location.
                return None;
            };
            match result {
                None => result = Some(stepped),
                Some(previous) if previous == stepped => {}
                Some(_) => return None,
            }
        }
        return result;
    }

    None
}

fn schema_node_at<'a>(
    root: &'a serde_json::Value,
    location: &Location,
) -> Option<&'a serde_json::Value> {
    let mut current = resolve_ref(root, root);
    for segment in location.iter() {
        current = step_into(root, current, &segment, MAX_SCHEMA_DEPTH)?;
    }
    Some(current)
}

fn declared_kind(root: &serde_json::Value, node: &serde_json::Value, depth: usize) -> DeclaredKind {
    let node = resolve_ref(root, node);

    if let Some(type_value) = node.get("type") {
        return match type_value {
            serde_json::Value::String(type_name) => kind_of(type_name),
            serde_json::Value::Array(type_names) => {
                let mut result = None;
                for type_name in type_names {
                    let Some(type_name) = type_name.as_str() else {
                        return DeclaredKind::Other;
                    };
                    if type_name == "null" {
                        continue;
                    }
                    let this = kind_of(type_name);
                    match result {
                        None => result = Some(this),
                        Some(previous) if previous == this => {}
                        Some(_) => return DeclaredKind::Other,
                    }
                }
                result.unwrap_or(DeclaredKind::Other)
            }
            _ => DeclaredKind::Other,
        };
    }

    if depth == 0 {
        return DeclaredKind::Other;
    }

    for combinator in ["anyOf", "oneOf"] {
        let Some(serde_json::Value::Array(alternatives)) = node.get(combinator) else {
            continue;
        };
        let mut result = None;
        for alternative in alternatives {
            let alternative = resolve_ref(root, alternative);
            if alternative.get("type").and_then(|t| t.as_str()) == Some("null") {
                continue;
            }
            let this = declared_kind(root, alternative, depth - 1);
            match result {
                None => result = Some(this),
                Some(previous) if previous == this => {}
                Some(_) => return DeclaredKind::Other,
            }
        }
        return result.unwrap_or(DeclaredKind::Other);
    }

    DeclaredKind::Other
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
    location: &Location,
    span: miette::SourceSpan,
) -> Result<serde_json::Value, crate::errors::ExpandErrorKind> {
    use crate::errors::ExpandErrorKind;
    use serde_json::Value;

    if !is_whole_expansion(original) {
        return Ok(Value::String(expanded));
    }
    match schema_node_at(schema, location)
        .map(|node| declared_kind(schema, node, MAX_SCHEMA_DEPTH))
        .unwrap_or(DeclaredKind::Other)
    {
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
        DeclaredKind::Other => Ok(Value::String(expanded)),
    }
}
