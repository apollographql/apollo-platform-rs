use crate::schema_ref::Resolver;
use jsonschema::paths::LocationSegment;
use serde_json::Value;

use crate::schema_ref;
use crate::schema_ref::resolve_ref_with;

/// A set of JSON Schema scalar types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ScalarTypes(u8);

impl ScalarTypes {
    const NULL: Self = Self(1);
    const BOOLEAN: Self = Self(1 << 1);
    const INTEGER: Self = Self(1 << 2);
    const NUMBER: Self = Self(1 << 3);
    const STRING: Self = Self(1 << 4);
    const ALL: Self = Self(0b1_1111);

    fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether a value of one of these types would be valid as far as `type` goes. As in JSON
    /// Schema, `number` also admits integers.
    fn admits(self, value: &Value) -> bool {
        match value {
            Value::Null => self.contains(Self::NULL),
            Value::Bool(_) => self.contains(Self::BOOLEAN),
            Value::Number(number) if number.is_f64() => self.contains(Self::NUMBER),
            Value::Number(_) => self.contains(Self::INTEGER) || self.contains(Self::NUMBER),
            Value::String(_) => self.contains(Self::STRING),
            Value::Array(_) | Value::Object(_) => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeclaredKind {
    Integer,
    Number,
    Boolean,
    String,
    /// Several scalar types, such as `"type": ["string", "number"]`.
    Scalars(ScalarTypes),
    Unspecified,
    Other,
}

impl DeclaredKind {
    fn scalar_types(self) -> Option<ScalarTypes> {
        match self {
            Self::Integer => Some(ScalarTypes::INTEGER),
            Self::Number => Some(ScalarTypes::NUMBER),
            Self::Boolean => Some(ScalarTypes::BOOLEAN),
            Self::String => Some(ScalarTypes::STRING),
            Self::Scalars(types) => Some(types),
            Self::Unspecified | Self::Other => None,
        }
    }

    /// Whether expansion reads the text as a YAML scalar rather than applying a declared type.
    fn resolves_like_yaml(self) -> bool {
        matches!(self, Self::Scalars(_) | Self::Unspecified)
    }
}

fn kind_of(type_name: &str) -> DeclaredKind {
    match type_name {
        "integer" => DeclaredKind::Integer,
        "number" => DeclaredKind::Number,
        "boolean" => DeclaredKind::Boolean,
        "string" => DeclaredKind::String,
        _ => DeclaredKind::Other,
    }
}

fn kind_of_value(value: &Value) -> Option<DeclaredKind> {
    match value {
        Value::Null => None,
        Value::Bool(_) => Some(DeclaredKind::Boolean),
        Value::Number(number) if number.is_f64() => Some(DeclaredKind::Number),
        Value::Number(_) => Some(DeclaredKind::Integer),
        Value::String(_) => Some(DeclaredKind::String),
        Value::Array(_) | Value::Object(_) => Some(DeclaredKind::Other),
    }
}

// Bound nesting through schema operators such as allOf and oneOf. Plain $ref chains use cycle
// detection and have no hop limit.
const MAX_SCHEMA_DEPTH: usize = 16;

// Type lookup follows only `$ref`. A schema reached through one of these could declare anything.
const UNFOLLOWED_REFERENCES: [&str; 2] = ["$dynamicRef", "$recursiveRef"];

// Alternatives for the value itself may mix scalar kinds. Alternatives for an enclosing object
// or array must agree: which one applies can depend on a sibling, such as an enum tag.
fn consensus(kinds: impl Iterator<Item = DeclaredKind>, scalars_may_differ: bool) -> DeclaredKind {
    let mut agreed: Option<DeclaredKind> = None;
    for kind in kinds {
        agreed = Some(match agreed {
            None => kind,
            Some(existing) if existing == kind => kind,
            Some(existing) if scalars_may_differ => {
                match (existing.scalar_types(), kind.scalar_types()) {
                    (Some(existing), Some(types)) => DeclaredKind::Scalars(existing.union(types)),
                    _ => return DeclaredKind::Other,
                }
            }
            Some(_) => return DeclaredKind::Other,
        });
    }
    agreed.unwrap_or(DeclaredKind::Other)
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
fn kind_at<'a>(
    resolver: &Resolver<'a>,
    node: &'a Value,
    path: &[LocationSegment<'_>],
    depth: usize,
) -> Option<DeclaredKind> {
    let mut unfollowed = false;
    let Ok((resolver, node)) = resolve_ref_with(resolver, node, |hop| {
        unfollowed |= UNFOLLOWED_REFERENCES
            .iter()
            .any(|keyword| hop.get(keyword).is_some());
    }) else {
        return Some(DeclaredKind::Other);
    };
    if unfollowed {
        return Some(DeclaredKind::Other);
    }
    let resolver = &resolver;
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
            LocationSegment::Property(name) => {
                match node
                    .get("properties")
                    .and_then(|properties| properties.get(name.as_ref()))
                {
                    Some(property) => Some(property),
                    // Matching the name against the patterns is unsupported.
                    None if node.get("patternProperties").is_some() => {
                        return Some(DeclaredKind::Other);
                    }
                    None => node.get("additionalProperties"),
                }
            }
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
            let kind = kind_at(resolver, child, remaining, MAX_SCHEMA_DEPTH);
            // A matching pattern also constrains a listed property, and matching is unsupported,
            // so the listed schema alone cannot justify reading the text as YAML.
            let patterns_may_apply = matches!(segment, LocationSegment::Property(_))
                && node.get("patternProperties").is_some();
            if patterns_may_apply && kind.is_some_and(DeclaredKind::resolves_like_yaml) {
                return Some(DeclaredKind::Other);
            }
            return kind;
        }
    } else if let Some(types) = node.get("type") {
        return Some(match types {
            Value::String(name) => kind_of(name),
            Value::Array(names) => {
                let kind = consensus(
                    names
                        .iter()
                        .filter(|name| name.as_str() != Some("null"))
                        .map(|name| name.as_str().map(kind_of).unwrap_or(DeclaredKind::Other)),
                    true,
                );
                match kind {
                    // `null` doesn't stop a single other type from applying, but a YAML null is
                    // one of the values a union admits.
                    DeclaredKind::Scalars(types) if names.iter().any(|name| name == "null") => {
                        DeclaredKind::Scalars(types.union(ScalarTypes::NULL))
                    }
                    kind => kind,
                }
            }
            _ => DeclaredKind::Other,
        });
    } else if let Some(values) = node.get("enum").and_then(Value::as_array) {
        return Some(consensus(values.iter().filter_map(kind_of_value), true));
    } else if let Some(value) = node.get("const") {
        return Some(kind_of_value(value).unwrap_or(DeclaredKind::Other));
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
            kinds.push(kind_at(resolver, member, path, depth - 1)?);
        }
        candidates.push(agreement(kinds.into_iter()));
    }
    for combinator in ["anyOf", "oneOf"] {
        if let Some(Value::Array(alternatives)) = node.get(combinator) {
            candidates.push(consensus(
                alternatives
                    .iter()
                    .filter_map(|alternative| kind_at(resolver, alternative, path, depth - 1)),
                path.is_empty(),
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

/// Resolves `text` as a null, boolean or number when the same text, written as a plain YAML
/// value, would parse as one of the `allowed` types. Otherwise the text stays a string.
fn resolve_like_yaml(text: String, allowed: ScalarTypes) -> Value {
    match yaml_scalar(&text) {
        Some(value) if allowed.admits(&value) => value,
        _ => Value::String(text),
    }
}

/// The null, boolean or number `text` would be written as a plain YAML value, if any.
fn yaml_scalar(text: &str) -> Option<Value> {
    #[derive(serde::Deserialize)]
    struct Literal {
        value: serde_yaml::Value,
    }

    // Every YAML null, boolean and number is spelled with these characters. Excluding the rest
    // rules out comments, quotes, anchors, tags, flow collections and surrounding whitespace, so
    // the text cannot carry YAML syntax into the value. A lone `-`, which YAML reads as a
    // sequence entry, fails to parse and stays a string.
    let is_single_scalar = text
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"+-._~".contains(&byte));
    if !is_single_scalar {
        return None;
    }
    match serde_yaml::from_str::<Literal>(&format!("value: {text}"))
        .ok()?
        .value
    {
        serde_yaml::Value::Null => Some(Value::Null),
        serde_yaml::Value::Bool(boolean) => Some(Value::Bool(boolean)),
        serde_yaml::Value::Number(number) => crate::yaml_number_to_json(&number).map(Value::Number),
        _ => None,
    }
}

pub(super) fn coerce(
    original: &str,
    expanded: String,
    resolver: &Resolver<'_>,
    path: &[LocationSegment<'_>],
    span: miette::SourceSpan,
) -> Result<serde_json::Value, crate::errors::ExpandErrorKind> {
    use crate::errors::ExpandErrorKind;
    use serde_json::Value;

    if !is_whole_expansion(original) {
        return Ok(Value::String(expanded));
    }
    let root = schema_ref::root(resolver);
    match kind_at(resolver, root, path, MAX_SCHEMA_DEPTH).unwrap_or(DeclaredKind::Other) {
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
        DeclaredKind::Scalars(allowed) => Ok(resolve_like_yaml(expanded, allowed)),
        DeclaredKind::Unspecified => Ok(resolve_like_yaml(expanded, ScalarTypes::ALL)),
        DeclaredKind::String | DeclaredKind::Other => Ok(Value::String(expanded)),
    }
}

#[cfg(test)]
mod tests;
