use quote::ToTokens;
use syn::parse_quote;

extern crate proc_macro;

mod codegen;
mod ir;
mod parse;

/// Turn a Rust structure or enum into a configuration structure.
///
/// See the `apollo-configuration` crate-level documentation for more.
#[proc_macro_attribute]
pub fn configuration(
    attr: proc_macro::TokenStream,
    input: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    let args = match parse::parse_configuration_attribute(attr.into()) {
        Ok(args) => args,
        Err(err) => return syn::Error::into_compile_error(err).into(),
    };

    match syn::parse::<syn::ItemStruct>(input.clone()) {
        Ok(input) => derive_configuration_struct(args, input)
            .unwrap_or_else(syn::Error::into_compile_error)
            .into(),
        Err(struct_err) => match syn::parse::<syn::ItemEnum>(input) {
            Ok(input) => derive_configuration_enum(args, input)
                .unwrap_or_else(syn::Error::into_compile_error)
                .into(),
            // TODO(@goto-bus-stop): pick the error to report based on the keyword that was used
            Err(_enum_err) => syn::Error::into_compile_error(struct_err).into(),
        },
    }
}

fn default_configuration_crate() -> syn::Path {
    parse_quote!(::apollo_configuration)
}

fn derive_configuration_struct(
    args: parse::ItemArgs,
    input: syn::ItemStruct,
) -> syn::Result<proc_macro2::TokenStream> {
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
        syn::Fields::Unnamed(fields) => {
            return Err(syn::Error::new_spanned(
                fields,
                "tuple structs are not yet supported",
            ));
        }
    };

    let ir = ir::ConfigStructDefinition {
        struct_token,
        name: ident,
        vis,
        generics,
        configuration_crate: args.crate_.unwrap_or_else(default_configuration_crate),
        attrs,
        fields: field_definitions,
    };

    Ok(codegen::generate_configuration_struct(ir))
}

fn derive_configuration_enum(
    args: parse::ItemArgs,
    input: syn::ItemEnum,
) -> syn::Result<proc_macro2::TokenStream> {
    let configuration_crate = args.crate_.unwrap_or_else(default_configuration_crate);
    let crate_str = configuration_crate.to_token_stream().to_string();
    let serde_crate = format!("{crate_str}::private::serde");
    let schemars_crate = format!("{crate_str}::private::schemars");

    // TODO(@goto-bus-stop): This should have a similar parse -> ir -> codegen system like structs
    // do, so we can implement more features. For now, it only provides some default attributes.
    let token_stream = quote::quote! {
        #[derive(
            ::std::fmt::Debug,
            ::std::clone::Clone,
            #configuration_crate::private::schemars::JsonSchema,
            #configuration_crate::private::serde::Deserialize,
        )]
        #[serde(crate = #serde_crate)]
        #[schemars(crate = #schemars_crate)]
        #[serde(rename_all = "snake_case", deny_unknown_fields)]
        #input
    };

    Ok(token_stream)
}

#[cfg(test)]
mod tests {
    use super::derive_configuration_struct;

    #[test]
    fn deny_tuple_struct() {
        let result = derive_configuration_struct(
            Default::default(),
            syn::parse_quote! {
                struct MyConfig(Inner);
            },
        );

        let Err(err) = result else {
            panic!("tuple struct should return error");
        };
        assert_eq!(err.to_string(), "tuple structs are not yet supported");
    }
}
