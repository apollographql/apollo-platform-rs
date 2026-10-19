//! Types a whole-value `${...}` expansion by the type the schema declares at its position.
//!
//! The document is validated once with every expansion left as text. Where a type error at an
//! expansion's location, or inside an enclosing `anyOf` or `oneOf` alternative, names an integer,
//! number or boolean, the text converts to that type. A converted value can change what the schema
//! declares elsewhere, as a boolean an `if` keys on does, so the document is validated again with
//! converted values in place until no more text converts. This can declare a type at text the
//! schema accepted, but never undoes a conversion.
//!
//! Where the schema accepts the text, one more validation replaces only that value with an object.
//! A type error there means the position declares text, so the text stays. No error means the
//! position is unconstrained, so the text takes its plain YAML reading if the position accepts that
//! too, and stays text otherwise.
//!
//! At a position that declares an integer, number or boolean, text that reads as null (empty, `~`
//! or `null`) is null if the position also admits null, and an expansion error otherwise.

use jsonschema::JsonType;
use jsonschema::ValidationError;
use jsonschema::error::TypeKind;
use jsonschema::error::ValidationErrorKind;
use jsonschema::paths::Location;
use miette::SourceSpan;
use serde_json::Value;

use crate::errors::ExpandErrorKind;
use crate::provenance::ProvenanceMap;

/// A whole-value expansion whose type the schema decides.
pub(super) struct Candidate {
    location: Location,
    original: String,
    expanded: String,
    span: SourceSpan,
}

/// What the schema declares at a position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Declared {
    /// Nothing constrains the value.
    Unconstrained,
    /// Integer, number or boolean.
    Scalar(JsonType),
    /// Text, several types, or a constraint other than a type.
    Text,
    /// No alternative can hold the text, such as an enumeration that does not list it.
    Rejects,
}

/// Record `expanded` as a candidate when it came from a whole-value expansion. The value stays
/// text until [`settle`] types it; a partial expansion such as `count-${env.N}` stays text.
pub(super) fn record(
    original: &str,
    expanded: String,
    location: Location,
    span: SourceSpan,
    candidates: &mut Vec<Candidate>,
) -> Value {
    if is_whole_expansion(original) {
        candidates.push(Candidate {
            location,
            original: original.to_owned(),
            expanded: expanded.clone(),
            span,
        });
    }
    Value::String(expanded)
}

/// Give each candidate in `instance` the type its position declares, and report text that does
/// not spell a declared integer, number or boolean.
pub(super) fn settle(
    validator: &jsonschema::Validator,
    instance: &mut Value,
    candidates: &[Candidate],
    injected: &ProvenanceMap,
) -> Vec<ExpandErrorKind> {
    if candidates.is_empty() {
        return Vec::new();
    }
    let errors: Vec<ValidationError<'_>> = validator.iter_errors(instance).collect();
    let declared: Vec<Declared> = candidates
        .iter()
        .map(|candidate| declared_at(&errors, &candidate.location, Some(&candidate.expanded)))
        .collect();
    drop(errors);

    // Convert declared types and keep text elsewhere, so each check below sees the document as it
    // will be validated.
    let mut errors = Vec::new();
    let mut checks: Vec<Check> = candidates
        .iter()
        .zip(&declared)
        .map(|(candidate, declared)| convert(instance, candidate, *declared, injected, &mut errors))
        .collect();

    // A conditional keyed on a converted value, such as `enabled: true`, may declare a type where
    // the text was accepted. Read those positions again with the converted values in place until
    // none converts. Converted positions are not read again, so the loop only converts more and
    // always ends.
    let mut converted = declared
        .iter()
        .any(|declared| matches!(declared, Declared::Scalar(_)));
    while converted
        && checks
            .iter()
            .any(|check| matches!(check, Check::Unconstrained))
    {
        let validation: Vec<ValidationError<'_>> = validator.iter_errors(instance).collect();
        let redeclared: Vec<(usize, Declared)> = candidates
            .iter()
            .zip(&checks)
            .enumerate()
            .filter(|(_, (_, check))| matches!(check, Check::Unconstrained))
            .filter_map(|(index, (candidate, _))| {
                match declared_at(&validation, &candidate.location, Some(&candidate.expanded)) {
                    declared @ Declared::Scalar(_) => Some((index, declared)),
                    _ => None,
                }
            })
            .collect();
        drop(validation);
        converted = !redeclared.is_empty();
        for (index, declared) in redeclared {
            checks[index] = convert(
                instance,
                &candidates[index],
                declared,
                injected,
                &mut errors,
            );
        }
    }

    // Each check changes only its own position, so the result does not depend on their order.
    let accepted: Vec<bool> = candidates
        .iter()
        .zip(&checks)
        .map(|(candidate, check)| match check {
            Check::Nothing => false,
            // An object-typed alternative accepts the object, so the YAML reading must be
            // accepted too.
            Check::Unconstrained => {
                accepts(
                    validator,
                    instance,
                    &candidate.location,
                    Value::Object(Default::default()),
                ) && yaml_scalar(&candidate.expanded)
                    .is_none_or(|value| accepts(validator, instance, &candidate.location, value))
            }
            Check::Null(_) => accepts(validator, instance, &candidate.location, Value::Null),
        })
        .collect();
    for ((candidate, check), accepted) in candidates.iter().zip(checks).zip(accepted) {
        let Some(slot) = instance.pointer_mut(candidate.location.as_str()) else {
            continue;
        };
        match check {
            Check::Unconstrained if accepted => {
                if let Some(value) = yaml_scalar(&candidate.expanded) {
                    *slot = value;
                }
            }
            Check::Null(_) if accepted => *slot = Value::Null,
            Check::Null(cause) => {
                *slot = Value::String(candidate.original.clone());
                errors.push(attributed(cause, candidate, injected));
            }
            Check::Unconstrained | Check::Nothing => {}
        }
    }
    errors
}

/// What remains to check at a candidate once declared types are converted.
enum Check {
    Nothing,
    /// The text was accepted: the position may be unconstrained.
    Unconstrained,
    /// The text reads as null but does not spell the declared type: null may be admitted.
    Null(ExpandErrorKind),
}

/// Put the value `candidate` takes where the schema declares `declared` into `instance`, and say
/// what remains to check there. Text that does not spell the declared type is reported in `errors`
/// unless it reads as null.
fn convert(
    instance: &mut Value,
    candidate: &Candidate,
    declared: Declared,
    injected: &ProvenanceMap,
    errors: &mut Vec<ExpandErrorKind>,
) -> Check {
    let Some(slot) = instance.pointer_mut(candidate.location.as_str()) else {
        return Check::Nothing;
    };
    match typed(declared, candidate) {
        Ok(value) => {
            *slot = value;
            if declared == Declared::Unconstrained {
                Check::Unconstrained
            } else {
                Check::Nothing
            }
        }
        // Text YAML reads as null, such as an empty value, is null where null is admitted.
        Err(cause) if yaml_scalar(&candidate.expanded) == Some(Value::Null) => Check::Null(cause),
        Err(cause) => {
            *slot = Value::String(candidate.original.clone());
            errors.push(attributed(cause, candidate, injected));
            Check::Nothing
        }
    }
}

/// `cause`, naming the injected source when `candidate` came from one.
fn attributed(
    cause: ExpandErrorKind,
    candidate: &Candidate,
    injected: &ProvenanceMap,
) -> ExpandErrorKind {
    match injected.lookup(candidate.location.as_str()) {
        Some(source) => super::injected_expansion_error(cause, source),
        None => cause,
    }
}

/// The value `candidate` takes where the schema declares `declared` there. Text an unconstrained
/// position accepts stays text until [`accepts`] confirms nothing declares a type there.
fn typed(declared: Declared, candidate: &Candidate) -> Result<Value, ExpandErrorKind> {
    let text = &candidate.expanded;
    let span = candidate.span;
    match declared {
        Declared::Unconstrained | Declared::Text | Declared::Rejects => {
            Ok(Value::String(text.clone()))
        }
        // YAML reads `true`, `True` and `TRUE`, and the same forms of `false`, as booleans.
        Declared::Scalar(JsonType::Boolean) => yaml_scalar(text)
            .filter(Value::is_boolean)
            .ok_or(ExpandErrorKind::NotABoolean { span }),
        Declared::Scalar(kind) => {
            let (parsed, declared) = match kind {
                JsonType::Integer => (parse_integer(text), "an integer"),
                _ => (parse_number(text), "a number"),
            };
            parsed
                .map(Value::Number)
                .ok_or(ExpandErrorKind::NotANumber { span, declared })
        }
    }
}

/// Whether the position at `location` accepts `probe` in place of its text while every other value
/// stays as it is, judged only by errors at `location`. A position that declares text rejects an
/// object, and one that does not admit null rejects null.
fn accepts(
    validator: &jsonschema::Validator,
    instance: &mut Value,
    location: &Location,
    probe: Value,
) -> bool {
    let Some(slot) = instance.pointer_mut(location.as_str()) else {
        return false;
    };
    let text = std::mem::replace(slot, probe);
    let errors: Vec<ValidationError<'_>> = validator.iter_errors(instance).collect();
    let accepts = declared_at(&errors, location, None) == Declared::Unconstrained;
    drop(errors);
    if let Some(slot) = instance.pointer_mut(location.as_str()) {
        *slot = text;
    }
    accepts
}

/// What `errors`, which all apply together, show the schema declares at `location` for `text`,
/// or, with `None`, for the object put there instead.
fn declared_at(
    errors: &[ValidationError<'_>],
    location: &Location,
    text: Option<&str>,
) -> Declared {
    let mut declared = Declared::Unconstrained;
    for error in errors {
        let at_location = error.instance_path() == location;
        let found = match error.kind() {
            ValidationErrorKind::Type { kind } if at_location => match text {
                Some(_) => declared_type(kind),
                None => Declared::Text,
            },
            ValidationErrorKind::Constant { .. } | ValidationErrorKind::Enum { .. }
                if at_location && text.is_some() =>
            {
                Declared::Rejects
            }
            // Every alternative that can hold the value must declare the same thing, so a tag
            // does not choose a field's type.
            ValidationErrorKind::AnyOf { context }
            | ValidationErrorKind::OneOfNotValid { context }
                if is_at_or_under(location.as_str(), error.instance_path().as_str()) =>
            {
                let mut alternatives = context
                    .iter()
                    .filter(|alternative| {
                        !alternative
                            .iter()
                            .any(|error| cannot_reach(error, location))
                    })
                    .map(|alternative| declared_at(alternative, location, text))
                    .filter(|declared| *declared != Declared::Rejects);
                match alternatives.next() {
                    None => Declared::Rejects,
                    Some(first) => alternatives.fold(first, |existing, other| {
                        combine(existing, other, JsonType::Number)
                    }),
                }
            }
            _ if at_location => Declared::Text,
            _ => continue,
        };
        // A declared scalar still converts where the value must also be one of listed constants,
        // as in `{"type": "integer", "enum": [1, 2]}`.
        declared = match (declared, found) {
            (Declared::Scalar(kind), Declared::Rejects)
            | (Declared::Rejects, Declared::Scalar(kind)) => Declared::Scalar(kind),
            (Declared::Rejects, _) | (_, Declared::Rejects) => Declared::Rejects,
            (Declared::Unconstrained, found) => found,
            (existing, Declared::Unconstrained) => existing,
            (existing, found) => combine(existing, found, JsonType::Integer),
        };
    }
    declared
}

/// What two declared types declare together: the same type, or `integer` and `number` combined
/// into `mixed`. Every integer is a number, so where both apply they declare an integer, and where
/// either may apply they declare a number.
fn combine(first: Declared, second: Declared, mixed: JsonType) -> Declared {
    match (first, second) {
        _ if first == second => first,
        (Declared::Scalar(JsonType::Integer), Declared::Scalar(JsonType::Number))
        | (Declared::Scalar(JsonType::Number), Declared::Scalar(JsonType::Integer)) => {
            Declared::Scalar(mixed)
        }
        _ => Declared::Text,
    }
}

/// What a type error at the text declares: a single integer, number or boolean, or nothing a
/// scalar text can hold. `null` is left aside.
fn declared_type(kind: &TypeKind) -> Declared {
    let mut types: Vec<JsonType> = match kind {
        TypeKind::Single(expected) => vec![*expected],
        TypeKind::Multiple(expected) => expected.iter().collect(),
    };
    types.retain(|expected| {
        !matches!(
            expected,
            JsonType::Null | JsonType::Object | JsonType::Array
        )
    });
    match types.as_slice() {
        [] => Declared::Rejects,
        [expected @ (JsonType::Integer | JsonType::Number | JsonType::Boolean)] => {
            Declared::Scalar(*expected)
        }
        [JsonType::Integer, JsonType::Number] | [JsonType::Number, JsonType::Integer] => {
            Declared::Scalar(JsonType::Number)
        }
        _ => Declared::Text,
    }
}

/// Whether `error` shows its alternative cannot hold a value at `location`: it expects another
/// type at an enclosing object, as `Option<Struct>`'s `null` or a unit enum variant does; it
/// accepts only `null` at `location`, as `Option<u32>`'s does; or it does not allow a property on
/// the way to `location`, as another variant of an enum does.
fn cannot_reach(error: &ValidationError<'_>, location: &Location) -> bool {
    let at = error.instance_path().as_str();
    match error.kind() {
        ValidationErrorKind::Type { kind } if at == location.as_str() => {
            matches!(kind, TypeKind::Single(JsonType::Null))
        }
        ValidationErrorKind::Type { .. } | ValidationErrorKind::FalseSchema => {
            is_at_or_under(location.as_str(), at)
        }
        ValidationErrorKind::AdditionalProperties { unexpected }
        | ValidationErrorKind::UnevaluatedProperties { unexpected } => {
            unexpected.iter().any(|key| {
                let key = key.replace('~', "~0").replace('/', "~1");
                is_at_or_under(location.as_str(), &format!("{at}/{key}"))
            })
        }
        _ => false,
    }
}

/// Whether the JSON pointer `location` is `ancestor` or lies beneath it.
fn is_at_or_under(location: &str, ancestor: &str) -> bool {
    location
        .strip_prefix(ancestor)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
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
    parse_integer(value).or_else(|| {
        value
            .parse::<f64>()
            .ok()
            .filter(|float| float.is_finite())
            .and_then(serde_json::Number::from_f64)
    })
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

#[cfg(test)]
mod tests;
