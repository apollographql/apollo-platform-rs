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

    /// Whether every value of one of `other`'s types has one of these types. As in JSON Schema,
    /// `number` also admits integers.
    fn admits_all(self, other: Self) -> bool {
        let admitted = if self.contains(Self::NUMBER) {
            self.union(Self::INTEGER)
        } else {
            self
        };
        admitted.contains(other)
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
    /// No constraint on the value: the schema is empty or only annotations.
    Unspecified,
    /// Constrained only by keywords type lookup doesn't read, such as `not` or `enum`.
    Unread,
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
            Self::Unspecified | Self::Unread | Self::Other => None,
        }
    }

    /// Whether this union allows every value `other` allows.
    fn admits(self, other: Self) -> bool {
        match (self, other.scalar_types()) {
            (Self::Scalars(union), Some(types)) => union.admits_all(types),
            _ => false,
        }
    }

    /// The kind once a constraint type lookup doesn't read also applies. A single declared type
    /// still applies. Reading the text as YAML could produce a value that the constraint
    /// rejects where the text would pass, so the text is kept instead.
    fn constrained(self) -> Self {
        match self {
            Self::Scalars(_) | Self::Unspecified => Self::Unread,
            kind => kind,
        }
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

// Bound nesting through schema operators such as allOf and oneOf. Plain $ref chains use cycle
// detection and have no hop limit.
const MAX_SCHEMA_DEPTH: usize = 16;

// Keywords that can constrain a value, on its own schema or an enclosing one, that type lookup
// doesn't read. Keywords that only apply to objects and arrays, such as `required`, and annotations
// such as `description` cannot reject a scalar.
const UNREAD_KEYWORDS: [&str; 20] = [
    // Applicators.
    "not",
    "if",
    "then",
    "else",
    "dependentSchemas",
    "dependencies",
    "contains",
    // References lookup doesn't follow.
    "$dynamicRef",
    "$recursiveRef",
    // Assertions on the value.
    "enum",
    "const",
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "multipleOf",
    "minLength",
    "maxLength",
    "pattern",
    "format",
];

fn has_unread_constraint(node: &Value) -> bool {
    node.as_object().is_some_and(|keywords| {
        keywords
            .iter()
            .any(|(keyword, value)| match keyword.as_str() {
                // `false` only rejects keys or items the other keywords don't cover, and `true`
                // admits them, so neither changes the type of a value.
                "unevaluatedProperties" | "unevaluatedItems" => value.is_object(),
                keyword => UNREAD_KEYWORDS.contains(&keyword),
            })
    })
}

/// What a container schema says about one of its elements.
enum ElementSchema<'a> {
    /// The subschema that governs the element.
    Governing(&'a Value),
    /// A listed property, beside which a `patternProperties` entry may also apply.
    BesidePatterns(&'a Value),
    /// A `patternProperties` entry may or may not govern the property.
    Unknown,
    /// Nothing describes the element.
    Absent,
}

/// Type lookup doesn't match `patternProperties` names against their patterns, so a pattern is
/// read only where it must govern every valid name: the sole pattern of an object that allows no
/// other names, as in the schema `schemars` gives a map with integer keys.
fn property_schema<'a>(node: &'a Value, name: &str) -> ElementSchema<'a> {
    let listed = node
        .get("properties")
        .and_then(Value::as_object)
        .and_then(|properties| properties.get(name));
    let additional = node.get("additionalProperties");
    let patterns = node
        .get("patternProperties")
        .and_then(Value::as_object)
        .filter(|patterns| !patterns.is_empty());
    match (listed, patterns) {
        (Some(listed), None) => ElementSchema::Governing(listed),
        (Some(listed), Some(_)) => ElementSchema::BesidePatterns(listed),
        (None, None) => additional.map_or(ElementSchema::Absent, ElementSchema::Governing),
        (None, Some(patterns)) => match patterns.values().next() {
            Some(sole) if patterns.len() == 1 && additional == Some(&Value::Bool(false)) => {
                ElementSchema::Governing(sole)
            }
            _ => ElementSchema::Unknown,
        },
    }
}

fn item_schema(node: &Value, index: usize) -> ElementSchema<'_> {
    node.get("prefixItems")
        .and_then(|items| items.get(index))
        .or_else(|| match node.get("items") {
            Some(Value::Array(items)) => items.get(index).or_else(|| node.get("additionalItems")),
            items => items,
        })
        .map_or(ElementSchema::Absent, ElementSchema::Governing)
}

const COMBINATORS: [&str; 3] = ["allOf", "anyOf", "oneOf"];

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

// An annotation-only `allOf` member adds no type constraint, a union narrows to a type it admits,
// and a declared type still applies beside constraints lookup doesn't read. Unsupported or
// conflicting declarations prevent coercion.
fn agreement(kinds: impl Iterator<Item = DeclaredKind>) -> DeclaredKind {
    let mut agreed = DeclaredKind::Unspecified;
    for kind in kinds {
        agreed = match (agreed, kind) {
            (agreed, DeclaredKind::Unspecified) => agreed,
            (DeclaredKind::Unspecified, kind) => kind,
            (agreed, kind) if agreed == kind => agreed,
            (DeclaredKind::Unread, kind) | (kind, DeclaredKind::Unread) => kind.constrained(),
            (union, kind) | (kind, union) if union.admits(kind) => kind,
            _ => return DeclaredKind::Other,
        };
    }
    agreed
}

// None excludes an alternative; Unspecified contributes no type constraint; Unread and Other keep
// the expanded text unless a declared type applies.
fn kind_at<'a>(
    resolver: &Resolver<'a>,
    node: &'a Value,
    path: &[LocationSegment<'_>],
    depth: usize,
) -> Option<DeclaredKind> {
    let mut unread = false;
    let Ok((resolver, node)) = resolve_ref_with(resolver, node, |hop| {
        unread |= has_unread_constraint(hop);
    }) else {
        return Some(DeclaredKind::Other);
    };
    let kind = declared_kind(&resolver, node, path, depth)?;
    Some(if unread { kind.constrained() } else { kind })
}

/// The kind `node`, with its references already followed, declares at `path`.
fn declared_kind<'a>(
    resolver: &Resolver<'a>,
    node: &'a Value,
    path: &[LocationSegment<'_>],
    depth: usize,
) -> Option<DeclaredKind> {
    if node == &Value::Bool(false) || node.get("type").and_then(Value::as_str) == Some("null") {
        return None;
    }
    // What the node itself declares: the subschema along the path, or its `type` at the value.
    let mut own = None;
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
            LocationSegment::Property(name) => property_schema(node, name),
            LocationSegment::Index(index) => item_schema(node, *index),
        };
        own = match child {
            ElementSchema::Governing(child) => {
                Some(kind_at(resolver, child, remaining, MAX_SCHEMA_DEPTH)?)
            }
            ElementSchema::BesidePatterns(child) => {
                Some(kind_at(resolver, child, remaining, MAX_SCHEMA_DEPTH)?.constrained())
            }
            ElementSchema::Unknown => Some(DeclaredKind::Unread),
            ElementSchema::Absent => None,
        };
    } else if let Some(types) = node.get("type") {
        own = Some(kind_of_types(types));
    }
    if !COMBINATORS
        .iter()
        .any(|combinator| node.get(combinator).is_some())
    {
        return Some(own.unwrap_or(DeclaredKind::Unspecified));
    }
    if depth == 0 {
        // Combinators past the depth limit go unread.
        return Some(own.map_or(DeclaredKind::Other, DeclaredKind::constrained));
    }
    // Sibling `allOf`, `anyOf` and `oneOf` keywords constrain the same value as the node's own
    // declaration, so they combine with it before the text can be read as YAML.
    //
    // Draft 7 ignores keywords beside `$ref`, so a generator targeting it wraps the reference
    // in `allOf` to keep a description or default. References in such a schema mostly arrive
    // wrapped, and ignoring `allOf` leaves them with no declared type.
    let mut candidates: Vec<DeclaredKind> = own.into_iter().collect();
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
            let kinds: Vec<_> = alternatives
                .iter()
                .filter_map(|alternative| kind_at(resolver, alternative, path, depth - 1))
                .collect();
            // An `anyOf` alternative that accepts any value leaves the value itself unconstrained.
            // Under `oneOf`, a value another alternative also accepts would be invalid.
            let accepts_anything = combinator == "anyOf"
                && path.is_empty()
                && kinds.contains(&DeclaredKind::Unspecified);
            candidates.push(if accepts_anything {
                DeclaredKind::Unspecified
            } else {
                consensus(kinds.into_iter(), path.is_empty())
            });
        }
    }
    Some(agreement(candidates.into_iter()))
}

/// The kind a `type` keyword declares.
fn kind_of_types(types: &Value) -> DeclaredKind {
    match types {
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
                // `null` doesn't stop a single other type from applying, but a YAML null is one
                // of the values a union admits.
                DeclaredKind::Scalars(types) if names.iter().any(|name| name == "null") => {
                    DeclaredKind::Scalars(types.union(ScalarTypes::NULL))
                }
                kind => kind,
            }
        }
        _ => DeclaredKind::Other,
    }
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
        DeclaredKind::String | DeclaredKind::Unread | DeclaredKind::Other => {
            Ok(Value::String(expanded))
        }
    }
}

#[cfg(test)]
mod tests;
