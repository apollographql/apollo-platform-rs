//! Helper functions for struct code generation

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::FieldDefinition;

/// Generate field value for JSON/GraphQL
pub fn generate_field_value(field: &FieldDefinition) -> TokenStream {
    let rust_name = &field.rust_name;
    let output_name = &field.output_name;

    quote! { (#output_name, serde_json::to_value(&self.#rust_name).unwrap_or(serde_json::Value::Null)) }
}
