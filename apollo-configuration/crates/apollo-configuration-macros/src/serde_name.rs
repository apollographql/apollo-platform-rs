//! Deserialization names for locating validation errors in configuration documents.

use syn::Attribute;
use syn::Meta;
use syn::Token;
use syn::punctuated::Punctuated;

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

#[derive(Clone, Copy, Default)]
pub(crate) struct ContainerRenames {
    /// Applies to struct fields, enum variants, or a struct variant's fields.
    pub(crate) rename_all: Option<RenameRule>,
    /// Cascades to the fields of an enum's struct variants.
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

/// Returns an expression producing the error collector for a field's value.
///
/// A `#[serde(flatten)]` field's properties appear directly in the parent object, so its errors
/// are reported at the parent's location rather than under the field's name.
pub(crate) fn field_errors(
    attrs: &[Attribute],
    ident: &syn::Ident,
    rename_all: Option<RenameRule>,
) -> proc_macro2::TokenStream {
    if serde_metas(attrs).any(|meta| meta.path().is_ident("flatten")) {
        quote::quote! { errors.inner() }
    } else {
        let key = field_key(attrs, ident, rename_all);
        quote::quote! { errors.nest(#key) }
    }
}

pub(crate) fn is_untagged(attrs: &[Attribute]) -> bool {
    serde_metas(attrs).any(|meta| meta.path().is_ident("untagged"))
}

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

fn ident_name(ident: &syn::Ident) -> String {
    ident.to_string().trim_start_matches("r#").to_owned()
}

fn explicit_rename(attrs: &[Attribute]) -> Option<String> {
    serde_metas(attrs).find_map(|meta| string_arg(&meta, "rename"))
}

fn rename_rule(meta: &Meta, key: &str) -> Option<RenameRule> {
    RenameRule::parse(&string_arg(meta, key)?)
}

/// Reads `<key> = "..."` or `<key>(deserialize = "...")`.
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

// Leave malformed attributes for serde to diagnose.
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
