//! Helper functions for struct code generation

use heck::{ToKebabCase, ToLowerCamelCase, ToShoutySnakeCase, ToUpperCamelCase};
use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::FieldDefinition;

/// Generate a runtime FieldCase match that resolves the field key from pre-computed literals.
///
/// Mirrors the logic in `enum_codegen::apollo::generate_field_key`. For explicit renames,
/// all arms return the same value (matching `FieldMetadata::name_for` behaviour).
pub(super) fn generate_field_key(field: &FieldDefinition) -> TokenStream {
    let rust_name = field.rust_name.to_string();
    let output_name = &field.output_name;

    let (snake, camel, pascal, screaming, kebab) = if output_name != &rust_name {
        let r = output_name.clone();
        (r.clone(), r.clone(), r.clone(), r.clone(), r)
    } else {
        (
            rust_name.clone(),
            rust_name.to_lower_camel_case(),
            rust_name.to_upper_camel_case(),
            rust_name.to_shouty_snake_case(),
            rust_name.to_kebab_case(),
        )
    };

    quote! {
        match config.field_case {
            ::apollo_errors::private::FieldCase::SnakeCase => #snake,
            ::apollo_errors::private::FieldCase::CamelCase => #camel,
            ::apollo_errors::private::FieldCase::PascalCase => #pascal,
            ::apollo_errors::private::FieldCase::ScreamingSnakeCase => #screaming,
            ::apollo_errors::private::FieldCase::KebabCase => #kebab,
        }
    }
}

/// Generate field value for JSON/GraphQL with a config-resolved key.
/// Returns `Option<(&str, Value)>` - None if the field is Option and value is None.
pub fn generate_field_value(field: &FieldDefinition) -> TokenStream {
    let private = quote!(::apollo_errors::private);
    let serde_json_crate = quote!(#private::serde_json);

    let rust_name = &field.rust_name;
    let field_key = generate_field_key(field);

    if field.is_option {
        quote! {
            self.#rust_name.as_ref().map(|__apollo_inner| {
                (#field_key, #serde_json_crate::to_value(__apollo_inner).unwrap_or(#serde_json_crate::Value::Null))
            })
        }
    } else {
        quote! {
            ::std::option::Option::Some((#field_key, #serde_json_crate::to_value(&self.#rust_name).unwrap_or(#serde_json_crate::Value::Null)))
        }
    }
}
