//! Lowering from parsed AST to intermediate representation.

use syn::{FnArg, ItemFn, Meta, Pat, PatType};

use crate::ir::{ManualAttribute, ParamAttribute, SpanConfig, TracedFn};
use crate::parse::TracedArgs;

/// Lowers the parsed AST to the intermediate representation.
pub fn lower(args: TracedArgs, func: ItemFn) -> TracedFn {
    let ItemFn {
        attrs,
        vis,
        sig,
        block,
    } = func;

    // Extract attributes from parameters and strip #[attr] annotations
    let (inputs, param_attributes) = extract_param_attributes(sig.inputs);

    // Convert manual attributes from parse format to IR format
    let manual_attributes = args
        .attributes
        .into_iter()
        .map(|a| ManualAttribute {
            key: a.key,
            value: a.value,
        })
        .collect();

    TracedFn {
        attrs,
        vis,
        is_async: sig.asyncness.is_some(),
        name: sig.ident.clone(),
        generics: sig.generics.clone(),
        inputs,
        output: sig.output,
        body: *block,
        span_config: SpanConfig {
            tracer: args.tracer,
            name: args.name,
            kind: args.kind,
            param_attributes,
            manual_attributes,
        },
    }
}

/// Extracts `#[attr]` and `#[attr("key")]` annotations from function parameters.
///
/// Returns the cleaned parameters (with #[attr] removed) and the extracted attributes.
fn extract_param_attributes(
    inputs: syn::punctuated::Punctuated<FnArg, syn::Token![,]>,
) -> (
    syn::punctuated::Punctuated<FnArg, syn::Token![,]>,
    Vec<ParamAttribute>,
) {
    let mut attributes = Vec::new();
    let mut cleaned_inputs = syn::punctuated::Punctuated::new();

    for arg in inputs {
        match arg {
            FnArg::Typed(mut pat_type) => {
                if let Some(attr) = extract_attr_annotation(&mut pat_type) {
                    attributes.push(attr);
                }
                cleaned_inputs.push(FnArg::Typed(pat_type));
            }
            FnArg::Receiver(receiver) => {
                cleaned_inputs.push(FnArg::Receiver(receiver));
            }
        }
    }

    (cleaned_inputs, attributes)
}

/// Extracts an `#[attr]` or `#[attr("key")]` annotation from a typed parameter.
///
/// If found, removes the annotation from the parameter and returns the ParamAttribute.
fn extract_attr_annotation(pat_type: &mut PatType) -> Option<ParamAttribute> {
    let mut attr_index = None;
    let mut custom_key = None;

    for (i, attr) in pat_type.attrs.iter().enumerate() {
        if attr.path().is_ident("attr") {
            attr_index = Some(i);

            // Check for custom key: #[attr("custom.key")]
            if let Meta::List(meta_list) = &attr.meta
                && let Ok(lit) = meta_list.parse_args::<syn::LitStr>()
            {
                custom_key = Some(lit.value());
            }
            break;
        }
    }

    let attr_index = attr_index?;

    // Remove the #[attr] annotation
    pat_type.attrs.remove(attr_index);

    // Get the parameter name
    let param_ident = match pat_type.pat.as_ref() {
        Pat::Ident(pat_ident) => pat_ident.ident.clone(),
        _ => return None, // Skip complex patterns
    };

    // Use custom key or parameter name
    let key = custom_key.unwrap_or_else(|| param_ident.to_string());

    Some(ParamAttribute { key, param_ident })
}
