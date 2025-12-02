//! Intermediate Representation (IR) - Validated error definition model
//!
//! This module defines the typed, validated representation of an error definition
//! after parsing from the AST. The IR is used by the code generator to produce
//! the final trait implementations.

mod code;
mod enum_def;
mod field;
mod struct_def;
mod variant;

pub use code::DiagnosticCode;
pub use enum_def::EnumDefinition;
pub use field::{FieldDefinition, RedactionStrategy};
pub use struct_def::StructDefinition;
pub use variant::{RegularVariantDefinition, TransparentVariantDefinition, VariantDefinition};

/// Top-level error definition - either an enum or a struct
#[derive(Debug, Clone)]
pub enum Definition {
    /// An enum error with multiple variants
    Enum(EnumDefinition),

    /// A struct error (single-variant)
    Struct(StructDefinition),
}
