use crate::parse::ItemArgs;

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
        Ok(value) => value,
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

fn derive_configuration_struct(
    args: ItemArgs,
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
        attrs,
        fields: field_definitions,
        validator: args.validator,
    };

    Ok(codegen::generate_configuration_struct(ir))
}

fn derive_configuration_enum(
    args: ItemArgs,
    input: syn::ItemEnum,
) -> syn::Result<proc_macro2::TokenStream> {
    let syn::ItemEnum {
        attrs,
        enum_token,
        generics,
        ident,
        vis,
        variants,
        brace_token: _,
    } = input;

    // Separate serde/schemars helper attributes from other attributes.
    // Helper attributes must come AFTER the derive that introduces them.
    let (derive_helper_attrs, attrs): (Vec<_>, Vec<_>) = attrs
        .into_iter()
        .partition(|attr| attr.path().is_ident("serde") || attr.path().is_ident("schemars"));

    let variant_definitions = variants
        .into_iter()
        .map(parse::parse_variant)
        .collect::<Result<Vec<_>, _>>()?;

    // Validate that at most one variant is marked as default
    let default_variants: Vec<_> = variant_definitions
        .iter()
        .filter(|v| v.is_default)
        .collect();
    if default_variants.len() > 1 {
        return Err(syn::Error::new(
            default_variants[1].name.span(),
            "only one variant can be marked as #[config(default)]",
        ));
    }

    // Validate that default variants don't have required fields
    if let Some(default_variant) = default_variants.first()
        && let ir::VariantFields::Struct(fields) = &default_variant.fields
    {
        for field in fields {
            if let Some(required_ident) = &field.required {
                return Err(syn::Error::new_spanned(
                    required_ident,
                    "cannot mark field as required in a #[config(default)] variant",
                ));
            }
        }
    }

    let ir = ir::ConfigEnumDefinition {
        enum_token,
        name: ident,
        vis,
        generics,
        attrs,
        derive_helper_attrs,
        variants: variant_definitions,
        validator: args.validator,
    };

    Ok(codegen::generate_configuration_enum(ir))
}

#[cfg(test)]
mod tests {
    use super::derive_configuration_enum;
    use super::derive_configuration_struct;

    fn pretty_print(tokens: proc_macro2::TokenStream) -> String {
        let file = syn::parse2(tokens).expect("valid tokens");
        prettyplease::unparse(&file)
    }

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

    mod expansion {
        use super::*;

        mod structs {
            use super::*;

            #[test]
            fn simple_struct() {
                let output = derive_configuration_struct(
                    Default::default(),
                    syn::parse_quote! {
                        struct SimpleConfig {
                            enabled: bool,
                            name: String,
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn unit_struct() {
                let output = derive_configuration_struct(
                    Default::default(),
                    syn::parse_quote! {
                        struct EmptyConfig;
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn public_struct() {
                let output = derive_configuration_struct(
                    Default::default(),
                    syn::parse_quote! {
                        pub struct PublicConfig {
                            pub enabled: bool,
                            pub(crate) internal: String,
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn struct_with_defaults() {
                let output = derive_configuration_struct(
                    Default::default(),
                    syn::parse_quote! {
                        struct ConfigWithDefaults {
                            #[config(default)]
                            enabled: bool,
                            #[config(default = "default_name".to_string())]
                            name: String,
                            #[config(default = 42)]
                            count: u32,
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn struct_with_required() {
                let output = derive_configuration_struct(
                    Default::default(),
                    syn::parse_quote! {
                        /// If there are any required fields, we should not generate a Default impl
                        struct ConfigWithRequired {
                            #[config(required)]
                            api_key: String,
                            #[config(default = false)]
                            debug: bool,
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn struct_all_required() {
                let output = derive_configuration_struct(
                    Default::default(),
                    syn::parse_quote! {
                        struct AllRequiredConfig {
                            #[config(required)]
                            host: String,
                            #[config(required)]
                            port: u16,
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn struct_with_validation() {
                let output = derive_configuration_struct(
                    Default::default(),
                    syn::parse_quote! {
                        struct ConfigWithValidation {
                            #[config(pattern(r"^[a-z]+$"))]
                            slug: String,
                            #[config(range(min = 1, max = 100))]
                            percentage: u8,
                            #[config(length(min = 1, max = 256))]
                            description: String,
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn struct_with_doc_comments() {
                let output = derive_configuration_struct(
                    Default::default(),
                    syn::parse_quote! {
                        /// Configuration for the server.
                        struct ServerConfig {
                            /// The host to bind to.
                            host: String,
                            /// The port number.
                            #[config(default = 8080)]
                            port: u16,
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn struct_with_generics() {
                let output = derive_configuration_struct(
                    Default::default(),
                    syn::parse_quote! {
                        struct GenericConfig<T> {
                            value: T,
                            name: String,
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn struct_preserves_existing_attributes() {
                let output = derive_configuration_struct(
                    Default::default(),
                    syn::parse_quote! {
                        #[derive(PartialEq)]
                        #[allow(dead_code)]
                        struct AttributedConfig {
                            #[serde(rename = "userName")]
                            user_name: String,
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn struct_with_cfg_attributes() {
                let output = derive_configuration_struct(
                    Default::default(),
                    syn::parse_quote! {
                        struct FeatureGatedConfig {
                            always_present: String,
                            #[cfg(feature = "optional")]
                            optional_field: String,
                            #[cfg(all(feature = "a", feature = "b"))]
                            multi_feature: String,
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }
        }

        mod enums {
            use super::*;

            #[test]
            fn simple_enum() {
                let output = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        enum LogLevel {
                            Debug,
                            Info,
                            Warn,
                            Error,
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn public_enum() {
                let output = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        pub enum Visibility {
                            Public,
                            Private,
                            Internal,
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn enum_with_tuple_variants() {
                let output = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        enum Value {
                            Int(i64),
                            Float(f64),
                            Text(String),
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn enum_with_struct_variants() {
                let output = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        enum Endpoint {
                            Http { url: String, timeout: u64 },
                            Grpc { host: String, port: u16 },
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn enum_with_doc_comments() {
                let output = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        /// The mode of operation.
                        enum Mode {
                            /// Development mode with debug features.
                            Development,
                            /// Production mode optimized for performance.
                            Production,
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn enum_preserves_existing_attributes() {
                let output = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        #[derive(PartialEq, Eq)]
                        #[allow(dead_code)]
                        enum Status {
                            #[serde(rename = "ACTIVE")]
                            Active,
                            #[serde(rename = "INACTIVE")]
                            Inactive,
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn enum_with_generics() {
                let output = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        enum Container<T> {
                            Empty,
                            Single(T),
                            Multiple(Vec<T>),
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn enum_with_default_unit_variant() {
                let output = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        enum LogLevel {
                            Debug,
                            #[config(default)]
                            Info,
                            Warn,
                            Error,
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn enum_with_default_tuple_variant() {
                let output = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        enum Value {
                            #[config(default)]
                            Int(i64),
                            Float(f64),
                            Text(String),
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn enum_with_default_struct_variant() {
                let output = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        enum Endpoint {
                            #[config(default)]
                            Http { url: String, timeout: u64 },
                            Grpc { host: String, port: u16 },
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn enum_multiple_defaults_error() {
                let result = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        enum Invalid {
                            #[config(default)]
                            First,
                            #[config(default)]
                            Second,
                        }
                    },
                );

                let Err(err) = result else {
                    panic!("multiple defaults should return error");
                };
                assert_eq!(
                    err.to_string(),
                    "only one variant can be marked as #[config(default)]"
                );
            }

            #[test]
            fn enum_struct_variant_with_field_defaults() {
                let output = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        enum Endpoint {
                            #[config(default)]
                            Http {
                                #[config(default = "http://localhost".to_string())]
                                url: String,
                                #[config(default = 30)]
                                timeout: u64,
                            },
                            Grpc {
                                #[config(required)]
                                host: String,
                                #[config(default = 9090)]
                                port: u16,
                            },
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn enum_struct_variant_with_required_fields() {
                let output = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        enum Auth {
                            ApiKey {
                                #[config(required)]
                                key: String,
                            },
                            Basic {
                                #[config(required)]
                                username: String,
                                #[config(required)]
                                password: String,
                            },
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn enum_default_variant_with_required_field_error() {
                let result = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        enum Invalid {
                            #[config(default)]
                            Variant {
                                #[config(required)]
                                field: String,
                            },
                        }
                    },
                );

                let Err(err) = result else {
                    panic!("default variant with required field should return error");
                };
                assert_eq!(
                    err.to_string(),
                    "cannot mark field as required in a #[config(default)] variant"
                );
            }

            #[test]
            fn enum_struct_variant_with_validation() {
                let output = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        enum Auth {
                            ApiKey {
                                #[config(pattern("^[A-Za-z0-9_-]+$"))]
                                key: String,
                            },
                            Timeout {
                                #[config(range(min = 1, max = 3600))]
                                seconds: u64,
                            },
                            Name {
                                #[config(length(min = 1, max = 100))]
                                value: String,
                            },
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn enum_struct_variant_with_custom_validation() {
                let output = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        enum EnumConfig {
                            #[config(default)]
                            Valid { valid_field: usize },
                            Invalid {
                                #[config(validate = always_errors)]
                                erroring_field: usize,
                            },
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }

            #[test]
            fn enum_struct_variant_with_cfg_attributes() {
                let output = derive_configuration_enum(
                    Default::default(),
                    syn::parse_quote! {
                        enum FeatureGatedEnum {
                            #[config(default)]
                            Http {
                                url: String,
                                #[cfg(feature = "timeout")]
                                timeout: u64,
                            },
                            Grpc {
                                host: String,
                                #[cfg(feature = "compression")]
                                compression: String,
                            },
                        }
                    },
                )
                .unwrap();

                insta::assert_snapshot!(pretty_print(output));
            }
        }
    }
}
