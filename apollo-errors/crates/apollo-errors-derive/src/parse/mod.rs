//! Parsing - Convert syn AST into our IR

mod diagnostic;
mod field;
mod http_status;
mod struct_parse;
mod variant;

use syn::{Data, DeriveInput, Result};

use crate::ir::{Definition, EnumDefinition};

use struct_parse::parse_struct;
use variant::parse_variant;

/// Parse a DeriveInput into a Definition (enum or struct)
pub(crate) fn parse_error_derive(input: DeriveInput) -> Result<Definition> {
    match input.data {
        Data::Enum(data_enum) => {
            // Parse each variant
            let mut variants = Vec::new();
            for variant in data_enum.variants {
                let variant_def = parse_variant(variant)?;
                variants.push(variant_def);
            }

            let error_def = EnumDefinition {
                name: input.ident,
                generics: input.generics,
                variants,
            };

            // Validate the error definition
            error_def.validate()?;

            Ok(Definition::Enum(error_def))
        }
        Data::Struct(data_struct) => {
            let struct_def = parse_struct(input.ident, input.generics, &input.attrs, data_struct)?;

            // Validate the struct definition
            struct_def.validate()?;

            Ok(Definition::Struct(struct_def))
        }
        Data::Union(_) => Err(syn::Error::new_spanned(
            input,
            "#[derive(Error)] cannot be used on unions",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{RedactionStrategy, VariantDefinition};
    use quote::quote;

    #[test]
    fn test_parse_simple_enum() {
        let input = quote! {
            enum MyError {
                #[error("Something went wrong")]
                #[diagnostic(code(test::error))]
                Simple,
            }
        };

        let parsed: DeriveInput = syn::parse2(input).unwrap();
        let result = parse_error_derive(parsed);
        assert!(result.is_ok());

        let Definition::Enum(error_def) = result.unwrap() else {
            panic!("Expected Enum definition");
        };
        assert_eq!(error_def.variants.len(), 1);

        let VariantDefinition::Regular(variant) = &error_def.variants[0] else {
            panic!("Expected Regular variant");
        };
        assert_eq!(variant.error_message, "Something went wrong");
        assert_eq!(variant.diagnostic_code, "TEST_ERROR");
    }

    #[test]
    fn test_parse_with_fields() {
        let input = quote! {
            enum MyError {
                #[error("Invalid port")]
                #[diagnostic(code(config::invalid_port))]
                InvalidPort {
                    #[extension]
                    #[redact(fixed = 4)]
                    port: u16,

                    #[extension]
                    config_file: String,
                },
            }
        };

        let parsed: DeriveInput = syn::parse2(input).unwrap();
        let result = parse_error_derive(parsed);
        assert!(result.is_ok());

        let Definition::Enum(error_def) = result.unwrap() else {
            panic!("Expected Enum definition");
        };
        let VariantDefinition::Regular(variant) = &error_def.variants[0] else {
            panic!("Expected Regular variant");
        };
        assert_eq!(variant.fields.len(), 2);

        let port_field = &variant.fields[0];
        assert_eq!(port_field.rust_name, "port");
        assert_eq!(port_field.output_name, "port");
        assert!(port_field.is_extension);
        assert_eq!(port_field.redaction, RedactionStrategy::Fixed(4));

        let config_field = &variant.fields[1];
        assert_eq!(config_field.rust_name, "config_file");
        assert_eq!(config_field.output_name, "configFile");
        assert!(config_field.is_extension);
        assert_eq!(config_field.redaction, RedactionStrategy::None);
    }

    #[test]
    fn test_parse_struct() {
        let input = quote! {
            #[error("Something went wrong")]
            #[diagnostic(code(test::error))]
            struct MyError {
                #[extension]
                field: String,
            }
        };

        let parsed: DeriveInput = syn::parse2(input).unwrap();
        let result = parse_error_derive(parsed);
        assert!(result.is_ok(), "Parsing failed: {result:?}");

        let Definition::Struct(struct_def) = result.unwrap() else {
            panic!("Expected Struct definition");
        };
        assert_eq!(struct_def.name, "MyError");
        assert_eq!(struct_def.error_message, "Something went wrong");
        assert_eq!(struct_def.diagnostic_code, "TEST_ERROR");
        assert_eq!(struct_def.fields.len(), 1);
        assert_eq!(struct_def.fields[0].rust_name, "field");
    }

    #[test]
    fn test_parse_consolidated_diagnostic_attrs() {
        let input = quote! {
            enum MyError {
                #[error("Invalid configuration")]
                #[diagnostic(code(config::invalid), help("Check your config"), url("https://example.com"))]
                InvalidConfig,
            }
        };

        let parsed: DeriveInput = syn::parse2(input).unwrap();
        let result = parse_error_derive(parsed);
        assert!(result.is_ok(), "Parsing failed: {result:?}");

        let Definition::Enum(error_def) = result.unwrap() else {
            panic!("Expected Enum definition");
        };
        let VariantDefinition::Regular(variant) = &error_def.variants[0] else {
            panic!("Expected Regular variant");
        };
        assert_eq!(variant.diagnostic_code, "CONFIG_INVALID");
        assert_eq!(variant.help_text, Some("Check your config".to_string()));
        assert_eq!(variant.url, Some("https://example.com".to_string()));
    }

    #[test]
    fn test_parse_transparent_variant() {
        let input = quote! {
            enum MyError {
                #[error("Something went wrong")]
                #[diagnostic(code(test::error))]
                Regular,

                #[diagnostic(transparent)]
                Inner(std::io::Error),
            }
        };

        let parsed: DeriveInput = syn::parse2(input).unwrap();
        let result = parse_error_derive(parsed);
        assert!(result.is_ok(), "Parsing failed: {result:?}");

        let Definition::Enum(error_def) = result.unwrap() else {
            panic!("Expected Enum definition");
        };
        assert_eq!(error_def.variants.len(), 2);

        let VariantDefinition::Regular(regular) = &error_def.variants[0] else {
            panic!("Expected Regular variant");
        };
        assert_eq!(regular.error_message, "Something went wrong");

        let VariantDefinition::Transparent(transparent) = &error_def.variants[1] else {
            panic!("Expected Transparent variant");
        };
        assert_eq!(transparent.name, "Inner");
    }

    #[test]
    fn test_transparent_variant_with_error_attr_fails() {
        let input = quote! {
            enum MyError {
                #[error("This should not be here")]
                #[diagnostic(transparent)]
                Inner(std::io::Error),
            }
        };

        let parsed: DeriveInput = syn::parse2(input).unwrap();
        let result = parse_error_derive(parsed);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("should not have #[error"),
            "Expected error about redundant #[error], got: {err}"
        );
    }

    #[test]
    fn test_transparent_variant_with_named_fields_fails() {
        let input = quote! {
            enum MyError {
                #[diagnostic(transparent)]
                Inner { source: std::io::Error },
            }
        };

        let parsed: DeriveInput = syn::parse2(input).unwrap();
        let result = parse_error_derive(parsed);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("exactly one unnamed field"),
            "Expected error about field structure, got: {err}"
        );
    }

    #[test]
    fn test_transparent_on_struct_fails() {
        let input = quote! {
            #[error("message")]
            #[diagnostic(transparent)]
            struct MyError;
        };

        let parsed: DeriveInput = syn::parse2(input).unwrap();
        let result = parse_error_derive(parsed);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("not valid on structs"),
            "Expected error about transparent on struct, got: {err}"
        );
    }
}
