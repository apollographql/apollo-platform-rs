//! Code generation - Generate trait implementations from IR

mod apollo;
mod debug;
mod diagnostic;
mod display;
mod error;
mod helpers;
mod registry;
mod struct_codegen;

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::{Definition, EnumDefinition};

use apollo::generate_apollo_error_impl;
use debug::generate_debug_impl;
use diagnostic::generate_diagnostic_impl;
use display::generate_display_impl;
use error::generate_error_impl;
use registry::generate_registry_entry;
use struct_codegen::generate_struct_impl;

/// Generate all trait implementations for a Definition (enum or struct)
pub fn generate(def: &Definition) -> TokenStream {
    match def {
        Definition::Enum(ir) => generate_enum(ir),
        Definition::Struct(ir) => generate_struct_impl(ir),
    }
}

/// Generate all trait implementations for an enum error
fn generate_enum(ir: &EnumDefinition) -> TokenStream {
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
