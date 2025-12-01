extern crate proc_macro;

mod codegen;
mod ir;
mod parse;

/// Turn a Rust structure or enum into a configuration structure.
///
/// See the `apollo-configuration` crate-level documentation for more.
#[proc_macro_attribute]
pub fn configuration(
    // TODO(@goto-bus-stop): error out if non-empty? or probably do something for enums?
    _attr: proc_macro::TokenStream,
    input: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    match syn::parse::<syn::ItemStruct>(input.clone()) {
        Ok(input) => derive_configuration_struct(input)
            .unwrap_or_else(syn::Error::into_compile_error)
            .into(),
        Err(struct_err) => match syn::parse::<syn::ItemEnum>(input) {
            Ok(input) => derive_configuration_enum(input)
                .unwrap_or_else(syn::Error::into_compile_error)
                .into(),
            // TODO(@goto-bus-stop): pick the error to report based on the keyword that was used
            Err(_enum_err) => syn::Error::into_compile_error(struct_err).into(),
        },
    }
}

fn derive_configuration_struct(input: syn::ItemStruct) -> syn::Result<proc_macro2::TokenStream> {
    let syn::ItemStruct {
        attrs,
        generics,
        ident,
        struct_token,
        vis,
        fields,
        semi_token: _,
    } = input;

    let field_definitions = match fields {
        syn::Fields::Unit => vec![],
        syn::Fields::Named(fields) => fields
            .named
            .into_iter()
            .map(parse::parse_named_field)
            .collect::<Result<Vec<_>, _>>()?,
        syn::Fields::Unnamed(_fields) => {
            // TODO(@goto-bus-stop): Should tuple structs even be allowed?
            // If so, a tuple struct should only support one member.
            todo!()
        }
    };

    let ir = ir::ConfigStructDefinition {
        struct_token,
        name: ident,
        vis,
        generics,
        attrs,
        fields: field_definitions,
    };

    Ok(codegen::generate_configuration_struct(ir))
}

fn derive_configuration_enum(input: syn::ItemEnum) -> syn::Result<proc_macro2::TokenStream> {
    let token_stream = quote::quote! {
        #[derive(
            ::std::fmt::Debug,
            ::std::clone::Clone,
            ::apollo_configuration::private::schemars::JsonSchema,
            ::apollo_configuration::private::serde::Deserialize,
        )]
        #[serde(crate = "::apollo_configuration::private::serde")]
        #[schemars(crate = "::apollo_configuration::private::schemars")]
        #[serde(rename_all = "snake_case", deny_unknown_fields)]
        #input
    };

    Ok(token_stream)

    /*
    let syn::ItemEnum {
        attrs,
        generics,
        ident,
        enum_token,
        vis,
        variants,
        brace_token: _,
    } = input;

    let variants = variants.into_iter()
        .map(parse::parse_variant)
        .collect::<Result<Vec<_>, _>>()?;

    let ir = ir::ConfigEnumDefinition {
        enum_token,
        name: ident,
        vis,
        generics,
        attrs,
        variants,
    };

    Ok(codegen::generate_configuration_struct(ir))
    */
}
