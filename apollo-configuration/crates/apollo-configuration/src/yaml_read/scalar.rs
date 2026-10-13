//! Scalar and tag resolution, following the rules `serde_yaml` 0.9 applied.
//!
//! `saphyr` resolves scalars too, but differently: it reads `017` as 17, an empty value as `""`
//! and `u64::MAX` as a float. Configuration files must keep meaning what they meant, so this
//! module reimplements `serde_yaml`'s rules instead.

use std::fmt;
use std::num::ParseIntError;

use saphyr_parser::ScalarStyle;
use saphyr_parser::Tag;
use serde_json::Number;

/// The prefix of the YAML core schema's tags, such as `!!int`.
const CORE_SCHEMA: &str = "tag:yaml.org,2002:";

/// What a scalar resolves to. A [`Scalar::String`] is the scalar's text, unchanged.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Scalar {
    Null,
    Bool(bool),
    Number(Number),
    NonFinite(NonFinite),
    String,
}

/// A YAML float that JSON cannot hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum NonFinite {
    Infinity,
    NegativeInfinity,
    NaN,
}

impl fmt::Display for NonFinite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            NonFinite::Infinity => ".inf",
            NonFinite::NegativeInfinity => "-.inf",
            NonFinite::NaN => ".nan",
        })
    }
}

/// How a node's tag affects it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TagKind {
    /// A core schema tag such as `!!int`, holding the part after the schema prefix.
    Core(String),
    /// A local tag such as `!custom`. A scalar resolves as if untagged, but the tag still sets
    /// the node apart when it is a mapping key.
    Local(String),
    /// Any other tag, such as `!<tag:example.com,2000:x>`. A scalar reads as a string.
    Global,
}

impl TagKind {
    pub(crate) fn of(tag: &Tag) -> Self {
        // A `%TAG` directive can split a tag at any point, and a verbatim tag such as
        // `!<tag:yaml.org,2002:int>` arrives with an empty handle, so only the whole tag tells.
        let tag = format!("{}{}", tag.handle, tag.suffix);
        if let Some(suffix) = tag.strip_prefix(CORE_SCHEMA) {
            TagKind::Core(suffix.to_owned())
        } else if tag.starts_with('!') {
            TagKind::Local(tag)
        } else {
            TagKind::Global
        }
    }
}

/// Resolves a scalar written as `text` in `style` with an optional `tag`.
///
/// # Errors
///
/// Returns `serde_yaml`'s message, without a path or position, when a core tag does not fit
/// the text or an integer needs 128 bits.
pub(crate) fn resolve(
    text: &str,
    style: ScalarStyle,
    tag: Option<&TagKind>,
) -> Result<Scalar, String> {
    match tag {
        Some(TagKind::Core(name)) => resolve_core(text, name),
        Some(TagKind::Global) => Ok(Scalar::String),
        Some(TagKind::Local(_)) | None if style == ScalarStyle::Plain => resolve_plain(text),
        Some(TagKind::Local(_)) | None => Ok(Scalar::String),
    }
}

fn resolve_plain(text: &str) -> Result<Scalar, String> {
    if text.is_empty() || is_null(text) {
        return Ok(Scalar::Null);
    }
    if let Some(boolean) = parse_bool(text) {
        return Ok(Scalar::Bool(boolean));
    }
    if let Some(integer) = parse_int(text) {
        return integer;
    }
    if !digits_but_not_number(text)
        && let Some(float) = parse_float(text)
    {
        return Ok(float);
    }
    Ok(Scalar::String)
}

fn resolve_core(text: &str, name: &str) -> Result<Scalar, String> {
    let resolved = match name {
        "bool" => parse_bool(text).map(Scalar::Bool).ok_or("a boolean"),
        "int" => return parse_int(text).unwrap_or_else(|| Err(invalid(text, "an integer"))),
        "float" => parse_float(text).ok_or("a float"),
        "null" => is_null(text).then_some(Scalar::Null).ok_or("null"),
        _ => Ok(Scalar::String),
    };
    resolved.map_err(|expected| invalid(text, expected))
}

fn invalid(text: &str, expected: &str) -> String {
    format!("invalid value: string {text:?}, expected {expected}")
}

fn is_null(text: &str) -> bool {
    matches!(text, "null" | "Null" | "NULL" | "~")
}

fn parse_bool(text: &str) -> Option<bool> {
    match text {
        "true" | "True" | "TRUE" => Some(true),
        "false" | "False" | "FALSE" => Some(false),
        _ => None,
    }
}

/// An integer from `i64::MIN` to `u64::MAX`, an error for one that needs 128 bits, or `None`
/// when `text` is not an integer.
fn parse_int(text: &str) -> Option<Result<Scalar, String>> {
    if let Some(integer) = parse_unsigned(text, u64::from_str_radix) {
        return Some(Ok(Scalar::Number(integer.into())));
    }
    if let Some(integer) = parse_negative(text, i64::from_str_radix) {
        return Some(Ok(Scalar::Number(integer.into())));
    }
    let too_wide = |integer: &dyn fmt::Display, kind| {
        format!("invalid type: integer `{integer}` as {kind}, expected any YAML value")
    };
    if let Some(integer) = parse_unsigned(text, u128::from_str_radix) {
        return Some(Err(too_wide(&integer, "u128")));
    }
    if let Some(integer) = parse_negative(text, i128::from_str_radix) {
        return Some(Err(too_wide(&integer, "i128")));
    }
    None
}

type FromStrRadix<T> = fn(&str, u32) -> Result<T, ParseIntError>;

/// `text` as a non-negative integer: decimal, or `0x`, `0o` or `0b` prefixed, with an optional `+`.
fn parse_unsigned<T>(text: &str, from_str_radix: FromStrRadix<T>) -> Option<T> {
    let unsigned = text.strip_prefix('+').unwrap_or(text);
    for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(digits) = unsigned.strip_prefix(prefix) {
            if digits.starts_with(['+', '-']) {
                return None;
            }
            if let Ok(integer) = from_str_radix(digits, radix) {
                return Some(integer);
            }
        }
    }
    if unsigned.starts_with(['+', '-']) || digits_but_not_number(text) {
        return None;
    }
    from_str_radix(unsigned, 10).ok()
}

/// `text` as a negative integer: decimal, or `-0x`, `-0o` or `-0b` prefixed.
fn parse_negative<T>(text: &str, from_str_radix: FromStrRadix<T>) -> Option<T> {
    for (prefix, radix) in [("-0x", 16), ("-0o", 8), ("-0b", 2)] {
        if let Some(digits) = text.strip_prefix(prefix)
            && let Ok(integer) = from_str_radix(&format!("-{digits}"), radix)
        {
            return Some(integer);
        }
    }
    if digits_but_not_number(text) {
        return None;
    }
    from_str_radix(text, 10).ok()
}

/// Whether `text` is a leading zero followed by digits, such as `017`: a string in YAML 1.2.
fn digits_but_not_number(text: &str) -> bool {
    let text = text.strip_prefix(['-', '+']).unwrap_or(text);
    text.len() > 1 && text.starts_with('0') && text[1..].bytes().all(|byte| byte.is_ascii_digit())
}

/// A float, including `.inf` and `.nan`. A literal that overflows, such as `1e400`, is not one.
fn parse_float(text: &str) -> Option<Scalar> {
    let unsigned = match text.strip_prefix('+') {
        Some(rest) if rest.starts_with(['+', '-']) => return None,
        Some(rest) => rest,
        None => text,
    };
    let non_finite = match (unsigned, text) {
        (".inf" | ".Inf" | ".INF", _) => Some(NonFinite::Infinity),
        (_, "-.inf" | "-.Inf" | "-.INF") => Some(NonFinite::NegativeInfinity),
        (_, ".nan" | ".NaN" | ".NAN") => Some(NonFinite::NaN),
        _ => None,
    };
    if let Some(non_finite) = non_finite {
        return Some(Scalar::NonFinite(non_finite));
    }
    let float = unsigned.parse::<f64>().ok()?;
    Number::from_f64(float).map(Scalar::Number)
}
