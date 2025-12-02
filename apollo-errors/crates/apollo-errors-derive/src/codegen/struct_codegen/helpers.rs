//! Helper functions for struct code generation

use proc_macro2::TokenStream;
use quote::quote;

use crate::codegen::helpers::redaction_strategy_to_tokens;
use crate::ir::{FieldDefinition, RedactionStrategy};

/// Generate field value with redaction for JSON/GraphQL
pub fn generate_field_value_with_redaction(field: &FieldDefinition) -> TokenStream {
    let rust_name = &field.rust_name;
    let output_name = &field.output_name;

    match field.redaction {
        RedactionStrategy::None | RedactionStrategy::Skip => {
            quote! { (#output_name, serde_json::to_value(&self.#rust_name).unwrap_or(serde_json::Value::Null)) }
        }
        _ => {
            let strategy_tokens = redaction_strategy_to_tokens(&field.redaction);
            quote! {
                (#output_name, serde_json::Value::String(
                    ::apollo_errors_core::private::redact_value(
                        &self.#rust_name.to_string(),
                        #strategy_tokens
                    )
                ))
            }
        }
    }
}
