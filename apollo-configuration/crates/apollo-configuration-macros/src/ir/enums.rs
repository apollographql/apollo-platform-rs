/// A variant within a configuration enum.
pub(crate) struct VariantDefinition {
    pub(crate) name: syn::Ident,

    /// Non-apollo-configuration variant attributes to pass through to the output.
    pub(crate) attrs: Vec<syn::Attribute>,

    pub(crate) fields: syn::Fields,
}

pub(crate) struct ConfigEnumDefinition {
    pub(crate) enum_token: syn::Token![enum],

    pub(crate) name: syn::Ident,

    pub(crate) vis: syn::Visibility,

    pub(crate) generics: syn::Generics,

    /// Non-serde/schemars enum attributes to pass through BEFORE the derives.
    pub(crate) attrs: Vec<syn::Attribute>,

    /// Serde/schemars helper attributes to pass through AFTER the derives.
    pub(crate) derive_helper_attrs: Vec<syn::Attribute>,

    pub(crate) variants: Vec<VariantDefinition>,
}
