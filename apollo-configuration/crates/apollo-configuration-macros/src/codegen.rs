use quote::ToTokens as _;
use quote::format_ident;
use quote::quote;
use syn::parse_quote;

use crate::ir::ConfigStructDefinition;
use crate::ir::DefaultValue;
use crate::ir::FieldDefinition;

fn generate_serde_default_attribute(
    field: &FieldDefinition,
    default_fn: Option<&syn::Ident>,
) -> Option<syn::Attribute> {
    match field.default_value()? {
        DefaultValue::Default => Some(parse_quote! {
            #[serde(default)]
        }),
        DefaultValue::Value(_value) => {
            let ident = default_fn.expect("custom value means an auxiliary function was defined");
            let ident_ref = format!("{ident}");

            Some(parse_quote! { #[serde(default = #ident_ref)] })
        }
    }
}

fn generate_default_impl<'a>(
    ty: &syn::Ident,
    fields: impl Iterator<Item = &'a FieldDefinition>,
) -> proc_macro2::TokenStream {
    let fields = fields.flat_map(|field| {
        let name = &field.name;
        let default_value = field.default_value()?;
        Some(quote! {
            #name : #default_value
        })
    });

    quote! {
        #[automatically_derived]
        impl ::core::default::Default for #ty {
            fn default() -> Self {
                Self {
                    #( #fields ),*
                }
            }
        }
    }
}

/// Returns a field and auxiliary definitions.
fn generate_field(parsed_field: FieldDefinition, default_fn: Option<&syn::Ident>) -> syn::Field {
    let default_attribute = generate_serde_default_attribute(&parsed_field, default_fn);

    let FieldDefinition {
        name,
        ty,
        vis,
        attrs,
        required: _,
        default_value: _,
        with,
        schemars_attrs,
    } = parsed_field;

    let mut field = syn::Field {
        attrs,
        ident: Some(name),
        ty,
        vis,
        mutability: syn::FieldMutability::None,
        colon_token: None,
    };

    field.attrs.extend(default_attribute);
    if !schemars_attrs.is_empty() {
        field.attrs.push(parse_quote! {
            #[schemars( #( #schemars_attrs ),* )]
        });
    }
    if let Some(path) = with {
        let path_str = path.into_token_stream().to_string();
        field.attrs.push(parse_quote! {
            // schemars will also use this.
            #[serde(with = #path_str)]
        });
    }

    field
}

struct FieldDefaultValues {
    fields: Vec<(syn::Ident, Option<syn::ItemFn>)>,
}

pub(crate) fn generate_configuration_struct(
    ir: ConfigStructDefinition,
) -> proc_macro2::TokenStream {
    let ConfigStructDefinition {
        struct_token,
        name,
        vis,
        generics,
        configuration_crate,
        attrs,
        fields,
    } = ir;

    let crate_str = configuration_crate.to_token_stream().to_string();
    let serde_crate = format!("{crate_str}::private::serde");
    let schemars_crate = format!("{crate_str}::private::schemars");

    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();

    let mut field_defaults = FieldDefaultValues { fields: vec![] };
    for field in &fields {
        let field_ty = &field.ty;
        let field_name = &field.name;
        let default_fn = match field.default_value() {
            Some(DefaultValue::Default) => None,
            Some(DefaultValue::Value(value)) => {
                let ident =
                    format_ident!("_apollo_configuration_default_value_{name}_{field_name}");
                Some(parse_quote! {
                    fn #ident() -> #field_ty {
                        #value
                    }
                })
            }
            None => continue,
        };

        field_defaults.fields.push((field.name.clone(), default_fn));
    }

    // Only generate a `Default` impl if there are no required fields in the type
    let default_impl = if field_defaults.fields.len() == fields.len() {
        generate_default_impl(&name, fields.iter())
    } else {
        Default::default()
    };

    let mut output_fields = vec![];
    for def in fields {
        let default_fn = field_defaults
            .fields
            .iter()
            .find(|(field_name, _)| *field_name == def.name)
            .and_then(|(_, default_fn)| default_fn.as_ref())
            .map(|default_fn| &default_fn.sig.ident);
        output_fields.push(generate_field(def, default_fn));
    }

    let output_fields = syn::Fields::Named(syn::FieldsNamed {
        brace_token: Default::default(),
        named: output_fields.into_iter().collect(),
    });

    let auxiliary_definitions = field_defaults
        .fields
        .into_iter()
        .flat_map(|(_, default_fn)| default_fn);

    quote! {
        #(#attrs)*
        #[derive(
            ::std::fmt::Debug,
            ::std::clone::Clone,
            #configuration_crate::private::schemars::JsonSchema,
            #configuration_crate::private::serde::Deserialize,
        )]
        #[serde(crate = #serde_crate)]
        #[schemars(crate = #schemars_crate)]
        #[serde(deny_unknown_fields)]
        #vis #struct_token #name #generics
        #output_fields

        #( #auxiliary_definitions )*
        #default_impl

        impl #impl_generics #configuration_crate::Configuration for #name #ty_generics #where_clause {}
    }
}
