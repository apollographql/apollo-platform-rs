//! Lowering from parsed AST to intermediate representation.

use syn::{FnArg, ItemFn, Meta, Pat, PatType};

use super::ir::{ManualAttribute, ParamAttribute, SpanConfig, TracedFn};
use super::parse::TracedArgs;

/// Lowers the parsed AST to the intermediate representation.
pub fn lower(args: TracedArgs, func: ItemFn) -> syn::Result<TracedFn> {
    let ItemFn {
        attrs,
        vis,
        modifiers,
        sig,
        block,
    } = func;

    modifiers.require_empty()?;
    let (inputs, param_attributes) = extract_param_attributes(sig.inputs)?;
    let manual_attributes = args
        .attributes
        .into_iter()
        .map(|a| ManualAttribute {
            key: a.key,
            value: a.value,
        })
        .collect();

    Ok(TracedFn {
        attrs,
        vis,
        async_token: sig.asyncness,
        name: sig.ident,
        generics: sig.generics,
        inputs,
        output: sig.output,
        body: *block,
        span_config: SpanConfig {
            scope: args.scope,
            name: args.name,
            kind: args.kind,
            param_attributes,
            manual_attributes,
        },
    })
}

/// Extracts `#[attr]` and `#[attr("key")]` annotations from function parameters.
///
/// Returns the cleaned parameters (with #[attr] removed) and the extracted attributes.
fn extract_param_attributes(
    inputs: syn::punctuated::Punctuated<FnArg, syn::Token![,]>,
) -> syn::Result<(
    syn::punctuated::Punctuated<FnArg, syn::Token![,]>,
    Vec<ParamAttribute>,
)> {
    let (cleaned, attrs, errors) = inputs.into_iter().fold(
        (syn::punctuated::Punctuated::new(), Vec::new(), Vec::new()),
        |(mut cleaned, mut attrs, mut errors), arg| {
            match arg {
                FnArg::Typed(mut pat_type) => {
                    match extract_attr_annotation(&mut pat_type) {
                        Ok(attr) => attrs.extend(attr),
                        Err(e) => errors.push(e),
                    }
                    cleaned.push(FnArg::Typed(pat_type));
                }
                FnArg::Receiver(receiver) => {
                    cleaned.push(FnArg::Receiver(receiver));
                }
            }
            (cleaned, attrs, errors)
        },
    );

    match combine_errors(errors) {
        Some(e) => Err(e),
        None => Ok((cleaned, attrs)),
    }
}

fn combine_errors(errors: Vec<syn::Error>) -> Option<syn::Error> {
    errors.into_iter().reduce(|mut acc, e| {
        acc.combine(e);
        acc
    })
}

/// Extracts an `#[attr]` or `#[attr("key")]` annotation from a typed parameter.
///
/// Returns:
/// - `Ok(Some(attr))` if `#[attr]` is found and valid
/// - `Ok(None)` if no `#[attr]` annotation is present
/// - `Err(...)` if `#[attr]` is present but malformed
fn extract_attr_annotation(pat_type: &mut PatType) -> syn::Result<Option<ParamAttribute>> {
    // Find the #[attr] or #[attr("key")] annotation
    let attr_index = pat_type
        .attrs
        .iter()
        .position(|attr| attr.path().is_ident("attr"));

    let Some(attr_index) = attr_index else {
        return Ok(None);
    };

    let attr = pat_type.attrs.remove(attr_index);

    // Parse the custom key if provided
    let custom_key = match &attr.meta {
        Meta::Path(_) => None,
        Meta::List(meta_list) => Some(meta_list.parse_args::<syn::LitStr>().map_err(|_| {
            syn::Error::new_spanned(
                meta_list,
                "expected string literal for attribute key, e.g., #[attr(\"custom.key\")]",
            )
        })?),
        Meta::NameValue(nv) => {
            return Err(syn::Error::new_spanned(
                nv,
                "expected #[attr] or #[attr(\"key\")], not #[attr = ...]",
            ));
        }
    };

    // Extract the parameter identifier
    let param_ident = match pat_type.pat.as_ref() {
        Pat::Ident(pat_ident) => pat_ident.ident.clone(),
        other => {
            return Err(syn::Error::new_spanned(
                other,
                "#[attr] can only be applied to simple identifier patterns, not destructuring patterns",
            ));
        }
    };

    let key = custom_key.map_or_else(|| param_ident.to_string(), |lit| lit.value());

    Ok(Some(ParamAttribute { key, param_ident }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lower_fn(func: ItemFn) -> syn::Result<TracedFn> {
        lower(TracedArgs::default(), func)
    }

    #[test]
    fn attr_with_invalid_argument_type() {
        let Err(err) = lower_fn(syn::parse_quote! {
            fn process(#[attr(123)] user_id: i64) {}
        }) else {
            panic!("expected error for invalid attr argument");
        };

        assert!(
            err.to_string()
                .contains("expected string literal for attribute key"),
            "got: {err}"
        );
    }

    #[test]
    fn attr_with_name_value_syntax() {
        let Err(err) = lower_fn(syn::parse_quote! {
            fn process(#[attr = "key"] user_id: i64) {}
        }) else {
            panic!("expected error for attr = value syntax");
        };

        assert!(
            err.to_string()
                .contains("expected #[attr] or #[attr(\"key\")]"),
            "got: {err}"
        );
    }

    #[test]
    fn attr_on_destructuring_pattern() {
        let Err(err) = lower_fn(syn::parse_quote! {
            fn process(#[attr] (a, b): (i32, i32)) {}
        }) else {
            panic!("expected error for attr on destructuring pattern");
        };

        assert!(
            err.to_string()
                .contains("can only be applied to simple identifier patterns"),
            "got: {err}"
        );
    }

    #[test]
    fn attr_without_arguments() {
        let ir = lower_fn(syn::parse_quote! {
            fn process(#[attr] user_id: i64) {}
        })
        .unwrap();

        assert_eq!(ir.span_config.param_attributes.len(), 1);
        assert_eq!(ir.span_config.param_attributes[0].key, "user_id");
    }

    #[test]
    fn attr_with_custom_key() {
        let ir = lower_fn(syn::parse_quote! {
            fn process(#[attr("custom.key")] user_id: i64) {}
        })
        .unwrap();

        assert_eq!(ir.span_config.param_attributes.len(), 1);
        assert_eq!(ir.span_config.param_attributes[0].key, "custom.key");
    }

    #[test]
    fn multiple_errors_are_reported() {
        let Err(err) = lower_fn(syn::parse_quote! {
            fn process(#[attr(123)] a: i32, #[attr = "x"] b: i32) {}
        }) else {
            panic!("expected errors");
        };

        let errors: Vec<_> = err.into_iter().collect();
        assert_eq!(errors.len(), 2, "expected 2 errors, got: {errors:?}");
    }
}
