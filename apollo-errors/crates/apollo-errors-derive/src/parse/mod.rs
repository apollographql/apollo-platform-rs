//! Parsing - Convert syn AST into our IR

mod diagnostic;
mod field;
mod http_status;
mod prefix;
mod variant;

use syn::{Data, DeriveInput, Result};

use crate::ir::ErrorDefinition;

use prefix::parse_code_prefix;
use variant::parse_variant;

/// Parse a DeriveInput into an ErrorDefinition
pub fn parse_error_derive(input: DeriveInput) -> Result<ErrorDefinition> {
    // Only enums are supported
    let Data::Enum(data_enum) = input.data else {
        return Err(syn::Error::new_spanned(
            input,
            "#[derive(Error)] can only be used on enums",
        ));
    };

    // Parse enum-level attributes
    let code_prefix = parse_code_prefix(&input.attrs)?;

    // Parse each variant
    let mut variants = Vec::new();
    for variant in data_enum.variants {
        let variant_def = parse_variant(variant, code_prefix.as_deref())?;
        variants.push(variant_def);
    }

    let error_def = ErrorDefinition {
        name: input.ident,
        generics: input.generics,
        code_prefix,
        variants,
    };

    // Validate the error definition
    error_def.validate()?;

    Ok(error_def)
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

        let error_def = result.unwrap();
        assert_eq!(error_def.variants.len(), 1);

        let VariantDefinition::Regular(variant) = &error_def.variants[0] else {
            panic!("Expected Regular variant");
        };
        assert_eq!(variant.error_message, "Something went wrong");
        assert_eq!(variant.diagnostic_code.constant, "TEST_ERROR");
    }

    #[test]
    fn test_parse_with_code_prefix() {
        let input = quote! {
            #[error_props(code_prefix = "MY_APP")]
            enum MyError {
                #[error("Error")]
                #[diagnostic(code(test::error))]
                Simple,
            }
        };

        let parsed: DeriveInput = syn::parse2(input).unwrap();
        let result = parse_error_derive(parsed);
        assert!(result.is_ok());

        let error_def = result.unwrap();
        assert_eq!(error_def.code_prefix, Some("MY_APP".to_string()));

        let VariantDefinition::Regular(variant) = &error_def.variants[0] else {
            panic!("Expected Regular variant");
        };
        assert_eq!(variant.diagnostic_code.full_code, "MY_APP_TEST_ERROR");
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

        let error_def = result.unwrap();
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
    fn test_reject_struct() {
        let input = quote! {
            struct MyError {
                field: String,
            }
        };

        let parsed: DeriveInput = syn::parse2(input).unwrap();
        let result = parse_error_derive(parsed);
        assert!(result.is_err());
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

        let error_def = result.unwrap();
        let VariantDefinition::Regular(variant) = &error_def.variants[0] else {
            panic!("Expected Regular variant");
        };
        assert_eq!(variant.diagnostic_code.constant, "CONFIG_INVALID");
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

                #[error(transparent)]
                Inner(std::io::Error),
            }
        };

        let parsed: DeriveInput = syn::parse2(input).unwrap();
        let result = parse_error_derive(parsed);
        assert!(result.is_ok(), "Parsing failed: {result:?}");

        let error_def = result.unwrap();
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
}
