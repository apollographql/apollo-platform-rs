use crate::ir::VariantDefinition;

pub(crate) fn parse_variant(input: syn::Variant) -> syn::Result<VariantDefinition> {
    let syn::Variant {
        attrs,
        ident,
        fields,
        discriminant: _,
    } = input;

    // For now, just pass through variants without special handling.
    // Future: parse #[config] attributes on variants for default variant selection, etc.

    Ok(VariantDefinition {
        name: ident,
        attrs,
        fields,
    })
}
