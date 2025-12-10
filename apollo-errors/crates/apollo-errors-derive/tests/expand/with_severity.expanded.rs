use apollo_errors::Error;
enum ErrorWithSeverity {
    #[error("Deprecated API usage")]
    #[diagnostic(code(api::deprecated), severity(Warning))]
    DeprecatedApi,
}
#[automatically_derived]
impl ::std::fmt::Display for ErrorWithSeverity {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match self {
            Self::DeprecatedApi => f.write_fmt(format_args!("Deprecated API usage")),
        }
    }
}
#[automatically_derived]
impl ::std::error::Error for ErrorWithSeverity {
    fn source(&self) -> ::std::option::Option<&(dyn ::std::error::Error + 'static)> {
        match self {
            Self::DeprecatedApi => ::std::option::Option::None,
        }
    }
}
#[automatically_derived]
impl ::apollo_errors_core::Error for ErrorWithSeverity {
    fn to_json(
        &self,
    ) -> ::std::result::Result<
        ::apollo_errors_core::private::serde_json::Value,
        ::apollo_errors_core::private::serde_json::Error,
    > {
        match self {
            Self::DeprecatedApi => {
                let code = ::apollo_errors_core::diagnostic_code(self);
                ::std::result::Result::Ok(
                    ::serde_json::Value::Object({
                        let mut object = ::serde_json::Map::new();
                        let _ = object
                            .insert(
                                ("error").into(),
                                ::serde_json::to_value(&code).unwrap(),
                            );
                        let _ = object
                            .insert(
                                ("message").into(),
                                ::serde_json::to_value(&"Deprecated API usage").unwrap(),
                            );
                        object
                    }),
                )
            }
        }
    }
    fn to_debug(&self) -> ::std::string::String {
        match self {
            Self::DeprecatedApi => {
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(format_args!("{0}", "DeprecatedApi"))
                })
            }
        }
    }
    fn to_html(&self) -> ::std::string::String {
        match self {
            Self::DeprecatedApi => {
                let code = ::apollo_errors_core::diagnostic_code(self);
                let help_html = ::apollo_errors_core::diagnostic_help(self)
                    .map(|h| ::alloc::__export::must_use({
                        ::alloc::fmt::format(
                            format_args!(
                                "<p class=\"error-help\">{0}</p>",
                                ::apollo_errors_core::private::HtmlEscaped(h),
                            ),
                        )
                    }))
                    .unwrap_or_default();
                let extensions_html = ::std::string::String::new();
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "<div class=\"error\">\n<h3 class=\"error-code\">{0}</h3>\n<p class=\"error-message\">{1}</p>\n{2}{3}\n</div>",
                            ::apollo_errors_core::private::HtmlEscaped(code),
                            ::apollo_errors_core::private::HtmlEscaped("Deprecated API usage",),
                            help_html, extensions_html,
                        ),
                    )
                })
            }
        }
    }
    fn to_graphql(
        &self,
    ) -> ::std::result::Result<
        ::apollo_errors_core::private::serde_json::Value,
        ::apollo_errors_core::private::serde_json::Error,
    > {
        match self {
            Self::DeprecatedApi => {
                let code = ::apollo_errors_core::diagnostic_code(self);
                ::std::result::Result::Ok(
                    ::serde_json::Value::Object({
                        let mut object = ::serde_json::Map::new();
                        let _ = object
                            .insert(
                                ("message").into(),
                                ::serde_json::to_value(&"Deprecated API usage").unwrap(),
                            );
                        let _ = object
                            .insert(
                                ("extensions").into(),
                                ::serde_json::Value::Object({
                                    let mut object = ::serde_json::Map::new();
                                    let _ = object
                                        .insert(
                                            ("code").into(),
                                            ::serde_json::to_value(&code).unwrap(),
                                        );
                                    object
                                }),
                            );
                        object
                    }),
                )
            }
        }
    }
    fn to_text(&self) -> ::std::string::String {
        match self {
            Self::DeprecatedApi => {
                let code = ::apollo_errors_core::diagnostic_code(self);
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!("[{0}] {1}", code, "Deprecated API usage"),
                    )
                })
            }
        }
    }
    fn http_status(&self) -> u16 {
        match self {
            Self::DeprecatedApi => 500u16,
        }
    }
}
static _APOLLO_ERROR_ERRORWITHSEVERITY_FIELDS_DEPRECATEDAPI: &[::apollo_errors_core::FieldMetadata] = &[];
static _APOLLO_ERROR_ERRORWITHSEVERITY_VARIANTS: &[::apollo_errors_core::VariantMetadata] = &[
    ::apollo_errors_core::VariantMetadata::Regular(::apollo_errors_core::RegularVariantMetadata {
        name: "DeprecatedApi",
        message: "Deprecated API usage",
        code: "api::deprecated",
        http_status: 500u16,
        help: None,
        url: None,
        severity: Some("Warning"),
        fields: _APOLLO_ERROR_ERRORWITHSEVERITY_FIELDS_DEPRECATEDAPI,
    }),
];
static _APOLLO_ERROR_ERRORWITHSEVERITY_METADATA: ::apollo_errors_core::ErrorMetadata = ::apollo_errors_core::ErrorMetadata {
    type_name: "ErrorWithSeverity",
    variants: _APOLLO_ERROR_ERRORWITHSEVERITY_VARIANTS,
};
fn _apollo_error_errorwithseverity_render_json(
    error: &(dyn std::error::Error + 'static),
) -> Option<
    ::std::result::Result<
        ::apollo_errors_core::private::serde_json::Value,
        ::apollo_errors_core::private::serde_json::Error,
    >,
> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithSeverity>() {
        return Some(::apollo_errors_core::Error::to_json(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithSeverity>>() {
        return Some(::apollo_errors_core::Error::to_json(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithSeverity>>() {
        return Some(::apollo_errors_core::Error::to_json(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithSeverity>>>()
    {
        return Some(::apollo_errors_core::Error::to_json(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithseverity_render_debug(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithSeverity>() {
        return Some(::apollo_errors_core::Error::to_debug(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithSeverity>>() {
        return Some(::apollo_errors_core::Error::to_debug(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithSeverity>>() {
        return Some(::apollo_errors_core::Error::to_debug(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithSeverity>>>()
    {
        return Some(::apollo_errors_core::Error::to_debug(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithseverity_render_html(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithSeverity>() {
        return Some(::apollo_errors_core::Error::to_html(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithSeverity>>() {
        return Some(::apollo_errors_core::Error::to_html(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithSeverity>>() {
        return Some(::apollo_errors_core::Error::to_html(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithSeverity>>>()
    {
        return Some(::apollo_errors_core::Error::to_html(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithseverity_render_graphql(
    error: &(dyn std::error::Error + 'static),
) -> Option<
    ::std::result::Result<
        ::apollo_errors_core::private::serde_json::Value,
        ::apollo_errors_core::private::serde_json::Error,
    >,
> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithSeverity>() {
        return Some(::apollo_errors_core::Error::to_graphql(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithSeverity>>() {
        return Some(::apollo_errors_core::Error::to_graphql(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithSeverity>>() {
        return Some(::apollo_errors_core::Error::to_graphql(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithSeverity>>>()
    {
        return Some(::apollo_errors_core::Error::to_graphql(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithseverity_render_text(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithSeverity>() {
        return Some(::apollo_errors_core::Error::to_text(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithSeverity>>() {
        return Some(::apollo_errors_core::Error::to_text(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithSeverity>>() {
        return Some(::apollo_errors_core::Error::to_text(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithSeverity>>>()
    {
        return Some(::apollo_errors_core::Error::to_text(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithseverity_http_status(
    error: &(dyn std::error::Error + 'static),
) -> Option<u16> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithSeverity>() {
        return Some(::apollo_errors_core::Error::http_status(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithSeverity>>() {
        return Some(::apollo_errors_core::Error::http_status(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithSeverity>>() {
        return Some(::apollo_errors_core::Error::http_status(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithSeverity>>>()
    {
        return Some(::apollo_errors_core::Error::http_status(box_arc.as_ref().as_ref()));
    }
    None
}
#[used]
#[unsafe(link_section = "__DATA,__linkmetnI9H1aT,regular,no_dead_strip")]
#[doc(hidden)]
static _APOLLO_ERROR_ERRORWITHSEVERITY_REGISTRY_ENTRY: ::apollo_errors_core::ErrorRegistryEntry = {
    #[allow(clippy::no_effect_underscore_binding)]
    unsafe fn __typecheck(_: ::apollo_errors_core::private::linkme::__private35::Void) {
        #[allow(clippy::ref_option_ref)]
        let __new = || -> fn() -> &'static ::apollo_errors_core::ErrorRegistryEntry {
            || &_APOLLO_ERROR_ERRORWITHSEVERITY_REGISTRY_ENTRY
        };
        unsafe {
            ::apollo_errors_core::private::linkme::DistributedSlice::private_typecheck(
                ::apollo_errors_core::private::ERROR_REGISTRY,
                __new(),
            );
        }
    }
    ::apollo_errors_core::ErrorRegistryEntry {
        type_id: std::any::TypeId::of::<ErrorWithSeverity>(),
        type_name: "ErrorWithSeverity",
        metadata: &_APOLLO_ERROR_ERRORWITHSEVERITY_METADATA,
        render_json: _apollo_error_errorwithseverity_render_json,
        render_debug: _apollo_error_errorwithseverity_render_debug,
        render_html: _apollo_error_errorwithseverity_render_html,
        render_graphql: _apollo_error_errorwithseverity_render_graphql,
        render_text: _apollo_error_errorwithseverity_render_text,
        http_status: _apollo_error_errorwithseverity_http_status,
    }
};
fn main() {}
