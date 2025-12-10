//! Helper functions for struct code generation

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::FieldDefinition;

/// Generate field value for JSON/GraphQL
pub fn generate_field_value(field: &FieldDefinition) -> TokenStream {
    // References to external crates
    let private = quote!(::apollo_errors_core::private);
    let serde_json_crate = quote!(#private::serde_json);

    let rust_name = &field.rust_name;
    let output_name = &field.output_name;

    quote! { (#output_name, #serde_json_crate::to_value(&self.#rust_name).unwrap_or(#serde_json_crate::Value::Null)) }
}
