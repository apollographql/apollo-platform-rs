//! Code generation helpers

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::VariantDefinition;

/// Build a pattern for destructuring a variant
pub fn build_variant_pattern(variant: &VariantDefinition) -> TokenStream {
    if variant.fields.is_empty() {
        // Unit variant
        quote! {}
    } else {
        // Named fields variant
        let field_names: Vec<_> = variant.fields.iter().map(|f| &f.rust_name).collect();

        quote! {
            { #(#field_names),* }
        }
    }
}

/// Generate match arms from variants using a closure for the body
pub fn generate_match_arms<F>(variants: &[VariantDefinition], body_fn: F) -> Vec<TokenStream>
where
    F: Fn(&VariantDefinition, &TokenStream) -> TokenStream,
{
    variants
        .iter()
        .map(|variant| {
            let variant_name = &variant.name;
            let pattern = build_variant_pattern(variant);
            let body = body_fn(variant, &pattern);

            quote! {
                Self::#variant_name #pattern => { #body }
            }
        })
        .collect()
}
