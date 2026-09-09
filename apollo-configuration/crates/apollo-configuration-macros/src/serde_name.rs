//! The key serde deserializes a field or variant from.
//!
//! Validation errors are reported by nesting an [`ErrorCollector`] under a key, and the key is
//! looked up in the user's document to find the span to point at. A key that never appears in the
//! document resolves to no span, and the diagnostic points at the start of the file instead of at
//! the offending value. So the key used for nesting has to be the one serde reads, which is the
//! Rust identifier only until a `rename` or `rename_all` attribute says otherwise.
//!
//! [`ErrorCollector`]: apollo_configuration::ErrorCollector

use syn::Attribute;
use syn::Meta;
use syn::Token;
use syn::punctuated::Punctuated;

/// A serde `rename_all` rule.
///
/// The casings are applied exactly as `serde_derive` applies them, including its treatment of
/// digits and consecutive capitals, so that a key derived here matches the key serde reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RenameRule {
    Lower,
    Upper,
    Pascal,
    Camel,
    Snake,
    ScreamingSnake,
    Kebab,
    ScreamingKebab,
}

impl RenameRule {
    /// Returns the rule serde spells `name`, or `None` for a spelling serde does not accept.
    fn parse(name: &str) -> Option<Self> {
        match name {
            "lowercase" => Some(Self::Lower),
            "UPPERCASE" => Some(Self::Upper),
            "PascalCase" => Some(Self::Pascal),
            "camelCase" => Some(Self::Camel),
            "snake_case" => Some(Self::Snake),
            "SCREAMING_SNAKE_CASE" => Some(Self::ScreamingSnake),
            "kebab-case" => Some(Self::Kebab),
            "SCREAMING-KEBAB-CASE" => Some(Self::ScreamingKebab),
            _ => None,
        }
    }

    /// Applies the rule to a field name, which serde assumes is already `snake_case`.
    pub(crate) fn apply_to_field(self, field: &str) -> String {
        match self {
            Self::Lower | Self::Snake => field.to_owned(),
            Self::Upper | Self::ScreamingSnake => field.to_ascii_uppercase(),
            Self::Pascal => {
                let mut pascal = String::new();
                let mut capitalize = true;
                for ch in field.chars() {
                    if ch == '_' {
                        capitalize = true;
                    } else if capitalize {
                        pascal.push(ch.to_ascii_uppercase());
                        capitalize = false;
                    } else {
                        pascal.push(ch);
                    }
                }
                pascal
            }
            Self::Camel => {
                let pascal = Self::Pascal.apply_to_field(field);
                pascal[..1].to_ascii_lowercase() + &pascal[1..]
            }
            Self::Kebab => field.replace('_', "-"),
            Self::ScreamingKebab => Self::ScreamingSnake.apply_to_field(field).replace('_', "-"),
        }
    }

    /// Applies the rule to a variant name, which serde assumes is already `PascalCase`.
    pub(crate) fn apply_to_variant(self, variant: &str) -> String {
        match self {
            Self::Pascal => variant.to_owned(),
            Self::Lower => variant.to_ascii_lowercase(),
            Self::Upper => variant.to_ascii_uppercase(),
            Self::Camel => variant[..1].to_ascii_lowercase() + &variant[1..],
            Self::Snake => {
                let mut snake = String::new();
                for (i, ch) in variant.char_indices() {
                    if i > 0 && ch.is_uppercase() {
                        snake.push('_');
                    }
                    snake.push(ch.to_ascii_lowercase());
                }
                snake
            }
            Self::ScreamingSnake => Self::Snake.apply_to_variant(variant).to_ascii_uppercase(),
            Self::Kebab => Self::Snake.apply_to_variant(variant).replace('_', "-"),
            Self::ScreamingKebab => Self::ScreamingSnake
                .apply_to_variant(variant)
                .replace('_', "-"),
        }
    }
}

/// The `rename_all` rules a container declares.
#[derive(Clone, Copy, Default)]
pub(crate) struct ContainerRenames {
    /// Applies to a struct's fields and to an enum's variants.
    pub(crate) rename_all: Option<RenameRule>,
    /// Applies to the fields of an enum's struct variants.
    pub(crate) rename_all_fields: Option<RenameRule>,
}

impl ContainerRenames {
    pub(crate) fn from_attrs(attrs: &[Attribute]) -> Self {
        let mut renames = Self::default();
        for meta in serde_metas(attrs) {
            if let Some(rule) = rename_rule(&meta, "rename_all") {
                renames.rename_all = Some(rule);
            }
            if let Some(rule) = rename_rule(&meta, "rename_all_fields") {
                renames.rename_all_fields = Some(rule);
            }
        }
        renames
    }
}

/// The key a struct field deserializes from.
pub(crate) fn field_key(
    attrs: &[Attribute],
    ident: &syn::Ident,
    rename_all: Option<RenameRule>,
) -> String {
    let ident = ident_name(ident);
    explicit_rename(attrs)
        .or_else(|| rename_all.map(|rule| rule.apply_to_field(&ident)))
        .unwrap_or(ident)
}

/// The key an enum variant deserializes from.
pub(crate) fn variant_key(
    attrs: &[Attribute],
    ident: &syn::Ident,
    rename_all: Option<RenameRule>,
) -> String {
    let ident = ident_name(ident);
    explicit_rename(attrs)
        .or_else(|| rename_all.map(|rule| rule.apply_to_variant(&ident)))
        .unwrap_or(ident)
}

/// The identifier as serde sees it: a raw identifier drops its `r#`.
fn ident_name(ident: &syn::Ident) -> String {
    ident.to_string().trim_start_matches("r#").to_owned()
}

/// The name a `#[serde(rename = ...)]` on this item gives it, deserialization side.
fn explicit_rename(attrs: &[Attribute]) -> Option<String> {
    serde_metas(attrs).find_map(|meta| string_arg(&meta, "rename"))
}

/// The rule a `#[serde(<key> = ...)]` names, if this meta is that attribute and serde knows the
/// spelling. An unknown spelling is left alone for serde to reject.
fn rename_rule(meta: &Meta, key: &str) -> Option<RenameRule> {
    RenameRule::parse(&string_arg(meta, key)?)
}

/// The deserialization-side string of a serde attribute written either as `<key> = "..."` or as
/// `<key>(deserialize = "...", serialize = "...")`.
///
/// Only the deserialization side is read: configuration is parsed, never written, so the
/// serialization name never appears in a document a diagnostic points at.
fn string_arg(meta: &Meta, key: &str) -> Option<String> {
    match meta {
        Meta::NameValue(name_value) if name_value.path.is_ident(key) => match &name_value.value {
            syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(lit),
                ..
            }) => Some(lit.value()),
            _ => None,
        },
        Meta::List(list) if list.path.is_ident(key) => list
            .parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
            .ok()?
            .iter()
            .find_map(|inner| string_arg(inner, "deserialize")),
        _ => None,
    }
}

/// Every comma-separated entry inside every `#[serde(...)]` attribute in `attrs`.
///
/// An attribute serde accepts but `syn::Meta` cannot represent is skipped rather than rejected:
/// this walk exists to find two names, and serde itself reports anything genuinely malformed.
fn serde_metas(attrs: &[Attribute]) -> impl Iterator<Item = Meta> + '_ {
    attrs
        .iter()
        .filter(|attr| attr.path().is_ident("serde"))
        .filter_map(|attr| {
            attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                .ok()
        })
        .flatten()
}
