use quote::quote;
use quote::ToTokens;

#[derive(Debug, Clone)]
pub(crate) enum DefaultValue {
    Value(syn::Expr),
    Default,
}

impl ToTokens for DefaultValue {
    fn to_tokens(&self, tokens: &mut proc_macro2::TokenStream) {
        match self {
            Self::Default => tokens.extend(quote! { Default::default() }),
            Self::Value(expr) => tokens.extend(expr.to_token_stream()),
        }
    }
}

/// A (named) field within a configuration structure.
#[derive(Debug)]
pub(crate) struct FieldDefinition {
    pub(crate) name: syn::Ident,

    pub(crate) ty: syn::Type,

    pub(crate) vis: syn::Visibility,

    /// Non-apollo-configuration field attributes to pass through to the output.
    pub(crate) attrs: Vec<syn::Attribute>,

    /// `Some(required)` if the field is marked as required.
    ///
    /// The identifier is provided to propagate source spans.
    pub(crate) required: Option<syn::Ident>,

    /// The configured default for the field. `None` does _not_ mean that there is no default, as
    /// there is a default...by default; it just means that one wasn't explicitly set.
    ///
    /// Use the `default_value()` method to get the _actual_ default.
    pub(crate) default_value: Option<DefaultValue>,

    /// Field attributes to pass through to `schemars`.
    pub(crate) schemars_attrs: Vec<proc_macro2::TokenStream>,
}

impl FieldDefinition {
    /// Returns the default value if one is configured; else returns the default default value if
    /// the field is not marked as required; else returns `None`.
    pub(crate) fn default_value(&self) -> Option<DefaultValue> {
        self.default_value
            .clone()
            .or_else(|| self.required.is_none().then_some(DefaultValue::Default))
    }
}

#[derive(Debug)]
pub(crate) struct ConfigStructDefinition {
    pub(crate) struct_token: syn::Token![struct],

    pub(crate) name: syn::Ident,

    pub(crate) vis: syn::Visibility,

    pub(crate) generics: syn::Generics,

    /// Non-apollo-configuration field attributes to pass through to the output.
    pub(crate) attrs: Vec<syn::Attribute>,

    // XXX(@goto-bus-stop): Only named fields are supported currently.
    pub(crate) fields: Vec<FieldDefinition>,
}

#[derive(Debug)]
pub(crate) struct VariantDefinition {
    // TODO
}

#[derive(Debug)]
pub(crate) struct ConfigEnumDefinition {
    pub(crate) enum_token: syn::Token![enum],

    pub(crate) name: syn::Ident,

    pub(crate) vis: syn::Visibility,

    pub(crate) generics: syn::Generics,

    /// Non-apollo-configuration field attributes to pass through to the output.
    pub(crate) attrs: Vec<syn::Attribute>,

    // XXX(@goto-bus-stop): Only named fields are supported currently.
    pub(crate) variants: Vec<VariantDefinition>,
}
