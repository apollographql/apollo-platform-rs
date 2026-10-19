//! Re-exports for internal use by the apollo-configuration-macros proc macro, and accessors for
//! this crate's integration tests.

pub use schemars;
pub use serde;

/// The schema keywords the secret walk classifies, by group: `MEMBERS`, `IN_PLACE` and
/// `REFERENCES` are followed, `INERT` apply no subschema. Any other keyword is unfollowed.
#[cfg(feature = "__check-secret-facts")]
pub fn secret_keyword_groups() -> [(&'static str, &'static [&'static str]); 4] {
    crate::secrets::keyword_groups()
}
