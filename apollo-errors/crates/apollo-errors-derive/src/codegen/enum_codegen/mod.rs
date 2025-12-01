//! Code generation for enum errors

mod apollo;
mod debug;
mod diagnostic;
mod display;
mod error;
mod helpers;
mod registry;

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::EnumDefinition;

pub use apollo::generate_apollo_error_impl;
pub use debug::generate_debug_impl;
pub use diagnostic::generate_diagnostic_impl;
pub use display::generate_display_impl;
pub use error::generate_error_impl;
pub use registry::generate_registry_entry;

/// Generate all trait implementations for an enum error
pub fn generate_enum_impl(ir: &EnumDefinition) -> TokenStream {
    let debug_impl = generate_debug_impl(ir);
    let display_impl = generate_display_impl(ir);
    let error_impl = generate_error_impl(ir);
    let diagnostic_impl = generate_diagnostic_impl(ir);
    let apollo_error_impl = generate_apollo_error_impl(ir);
    let registry_entry = generate_registry_entry(ir);

    quote! {
        #debug_impl
        #display_impl
        #error_impl
        #diagnostic_impl
        #apollo_error_impl
        #registry_entry
    }
}
