use super::FieldDefinition;

pub(crate) struct ConfigStructDefinition {
    pub(crate) struct_token: syn::Token![struct],

    pub(crate) name: syn::Ident,

    pub(crate) vis: syn::Visibility,

    pub(crate) generics: syn::Generics,

    /// Non-apollo-configuration field attributes to pass through to the output.
    pub(crate) attrs: Vec<syn::Attribute>,

    pub(crate) fields: Vec<FieldDefinition>,
}
