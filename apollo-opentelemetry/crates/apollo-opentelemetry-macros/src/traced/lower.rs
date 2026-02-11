//! Lowering from parsed AST to intermediate representation.

use syn::{FnArg, ItemFn, Meta, Pat, PatType};

use super::ir::{ManualAttribute, ParamAttribute, SpanConfig, TracedFn};
use super::parse::TracedArgs;

/// Lowers the parsed AST to the intermediate representation.
pub fn lower(args: TracedArgs, func: ItemFn) -> TracedFn {
    let ItemFn {
        attrs,
        vis,
        sig,
        block,
    } = func;

    let (inputs, param_attributes) = extract_param_attributes(sig.inputs);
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
        async_token: sig.asyncness,
        name: sig.ident,
        generics: sig.generics,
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
    let (attr_index, custom_key) = pat_type.attrs.iter().enumerate().find_map(|(i, attr)| {
        if let Meta::List(meta_list) = &attr.meta {
            Some((
                i,
                meta_list
                    .parse_args::<syn::LitStr>()
                    .ok()
                    .map(|lit| lit.value()),
            ))
        } else {
            None
        }
    })?;

    pat_type.attrs.remove(attr_index);

    let param_ident = match pat_type.pat.as_ref() {
        Pat::Ident(pat_ident) => pat_ident.ident.clone(),
        _ => return None,
    };

    let key = custom_key.unwrap_or_else(|| param_ident.to_string());

    Some(ParamAttribute { key, param_ident })
}
