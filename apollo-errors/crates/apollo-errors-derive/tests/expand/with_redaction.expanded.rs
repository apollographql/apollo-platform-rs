use apollo_errors::Error;
enum ErrorWithRedaction {
    #[error("Auth failed")]
    #[diagnostic(code(auth::failed))]
    Failed {
        #[extension]
        username: String,
        #[extension]
        #[redact(fixed = 4)]
        password: String,
    },
}
#[automatically_derived]
impl ::std::fmt::Debug for ErrorWithRedaction {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match self {
            Self::Failed { ref username, ref password } => {
                let mut debug_struct = f.debug_struct("Failed");
                debug_struct.field("username", username);
                debug_struct.field("password", password);
                debug_struct.finish()
            }
        }
    }
}
#[automatically_derived]
impl ::std::fmt::Display for ErrorWithRedaction {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match self {
            Self::Failed { ref username, ref password } => {
                f.write_fmt(format_args!("Auth failed"))
            }
        }
    }
}
#[automatically_derived]
impl ::std::error::Error for ErrorWithRedaction {
    fn source(&self) -> ::std::option::Option<&(dyn ::std::error::Error + 'static)> {
        match self {
            Self::Failed { ref username, ref password } => ::std::option::Option::None,
        }
    }
}
#[automatically_derived]
impl ::apollo_errors_core::Error for ErrorWithRedaction {
    fn to_json(&self) -> ::std::result::Result<serde_json::Value, serde_json::Error> {
        match self {
            Self::Failed { ref username, ref password } => {
                let __code = ::miette::Diagnostic::code(self)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "UNKNOWN_ERROR".to_string());
                let __message = ::std::string::ToString::to_string(self);
                let mut __obj = (/*ERROR*/);
                if let serde_json::Value::Object(ref mut __map) = __obj {
                    let (__key, __value) = (
                        "username",
                        serde_json::to_value(username).unwrap_or(serde_json::Value::Null),
                    );
                    __map.insert(__key.to_string(), __value);
                    let (__key, __value) = (
                        "password",
                        serde_json::Value::String(
                            ::apollo_errors_core::private::redact_value(
                                &password.to_string(),
                                ::apollo_errors_core::RedactionStrategy::Fixed(4usize),
                            ),
                        ),
                    );
                    __map.insert(__key.to_string(), __value);
                }
                ::std::result::Result::Ok(__obj)
            }
        }
    }
    fn to_debug(&self) -> ::std::string::String {
        match self {
            Self::Failed { ref username, ref password } => {
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "{0} {{ {1} }}", "Failed", [::alloc::__export::must_use({
                            ::alloc::fmt::format(format_args!("{0}: {1}", "username",
                            ::alloc::__export::must_use({
                            ::alloc::fmt::format(format_args!("{0:?}", username)) }),),)
                            }), ::alloc::__export::must_use({
                            ::alloc::fmt::format(format_args!("{0}: {1}", "password",
                            ::apollo_errors_core::private::redact_value(& password
                            .to_string(),
                            ::apollo_errors_core::RedactionStrategy::Fixed(4usize),),),)
                            }),].join(", "),
                        ),
                    )
                })
            }
        }
    }
    fn to_html(&self) -> ::std::string::String {
        match self {
            Self::Failed { ref username, ref password } => {
                let __code = ::miette::Diagnostic::code(self)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "UNKNOWN_ERROR".to_string());
                let __message = ::std::string::ToString::to_string(self);
                let __help_html = ::miette::Diagnostic::help(self)
                    .map(|h| ::alloc::__export::must_use({
                        ::alloc::fmt::format(
                            format_args!("<p class=\"error-help\">{0}</p>", h),
                        )
                    }))
                    .unwrap_or_default();
                let __extensions_html = {
                    let mut __fields = Vec::new();
                    __fields
                        .push(
                            ::alloc::__export::must_use({
                                ::alloc::fmt::format(
                                    format_args!(
                                        "<div class=\"error-field\"><span class=\"field-name\">{0}:</span> <span class=\"field-value\">{1}</span></div>",
                                        "username", ::alloc::__export::must_use({
                                        ::alloc::fmt::format(format_args!("{0}", username)) }),
                                    ),
                                )
                            }),
                        );
                    __fields
                        .push(
                            ::alloc::__export::must_use({
                                ::alloc::fmt::format(
                                    format_args!(
                                        "<div class=\"error-field\"><span class=\"field-name\">{0}:</span> <span class=\"field-value\">{1}</span></div>",
                                        "password", ::apollo_errors_core::private::redact_value(&
                                        password.to_string(),
                                        ::apollo_errors_core::RedactionStrategy::Fixed(4usize),),
                                    ),
                                )
                            }),
                        );
                    ::alloc::__export::must_use({
                        ::alloc::fmt::format(
                            format_args!(
                                "\n<div class=\"error-extensions\">\n{0}\n</div>", __fields
                                .join("\n"),
                            ),
                        )
                    })
                };
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "<div class=\"error\">\n<h3 class=\"error-code\">{0}</h3>\n<p class=\"error-message\">{1}</p>\n{2}{3}\n</div>",
                            __code, __message, __help_html, __extensions_html,
                        ),
                    )
                })
            }
        }
    }
    fn to_graphql(&self) -> ::std::result::Result<serde_json::Value, serde_json::Error> {
        match self {
            Self::Failed { ref username, ref password } => {
                let __code = ::miette::Diagnostic::code(self)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "UNKNOWN_ERROR".to_string());
                let __message = ::std::string::ToString::to_string(self);
                let mut __extensions = (/*ERROR*/);
                if let serde_json::Value::Object(ref mut __map) = __extensions {
                    let (__key, __value) = (
                        "username",
                        serde_json::to_value(username).unwrap_or(serde_json::Value::Null),
                    );
                    __map.insert(__key.to_string(), __value);
                    let (__key, __value) = (
                        "password",
                        serde_json::Value::String(
                            ::apollo_errors_core::private::redact_value(
                                &password.to_string(),
                                ::apollo_errors_core::RedactionStrategy::Fixed(4usize),
                            ),
                        ),
                    );
                    __map.insert(__key.to_string(), __value);
                }
                ::std::result::Result::Ok((/*ERROR*/))
            }
        }
    }
    fn to_text(&self) -> ::std::string::String {
        match self {
            Self::Failed { ref username, ref password } => {
                let __code = ::miette::Diagnostic::code(self)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "UNKNOWN_ERROR".to_string());
                let __message = ::std::string::ToString::to_string(self);
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(format_args!("[{0}] {1}", __code, __message))
                })
            }
        }
    }
    fn http_status(&self) -> u16 {
        match self {
            Self::Failed { ref username, ref password } => 500u16,
        }
    }
}
static _APOLLO_ERROR_ERRORWITHREDACTION_FIELDS_FAILED: &[::apollo_errors_core::FieldMetadata] = &[
    ::apollo_errors_core::FieldMetadata {
        rust_name: "username",
        output_name: "username",
        ty: "String",
        is_extension: true,
        redaction: ::apollo_errors_core::RedactionStrategy::None,
    },
    ::apollo_errors_core::FieldMetadata {
        rust_name: "password",
        output_name: "password",
        ty: "String",
        is_extension: true,
        redaction: ::apollo_errors_core::RedactionStrategy::Fixed(4usize),
    },
];
static _APOLLO_ERROR_ERRORWITHREDACTION_VARIANTS: &[::apollo_errors_core::VariantMetadata] = &[
    ::apollo_errors_core::VariantMetadata::Regular(::apollo_errors_core::RegularVariantMetadata {
        name: "Failed",
        message: "Auth failed",
        code: "AUTH_FAILED",
        http_status: 500u16,
        help: None,
        url: None,
        severity: None,
        fields: _APOLLO_ERROR_ERRORWITHREDACTION_FIELDS_FAILED,
    }),
];
static _APOLLO_ERROR_ERRORWITHREDACTION_METADATA: ::apollo_errors_core::ErrorMetadata = ::apollo_errors_core::ErrorMetadata {
    type_name: "ErrorWithRedaction",
    variants: _APOLLO_ERROR_ERRORWITHREDACTION_VARIANTS,
};
fn _apollo_error_errorwithredaction_render_json(
    error: &(dyn std::error::Error + 'static),
) -> Option<::std::result::Result<serde_json::Value, serde_json::Error>> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithRedaction>() {
        return Some(::apollo_errors_core::Error::to_json(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithRedaction>>() {
        return Some(::apollo_errors_core::Error::to_json(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithRedaction>>() {
        return Some(::apollo_errors_core::Error::to_json(arc.as_ref()));
    }
    if let Some(box_arc) = error
        .downcast_ref::<Box<std::sync::Arc<ErrorWithRedaction>>>()
    {
        return Some(::apollo_errors_core::Error::to_json(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithredaction_render_debug(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithRedaction>() {
        return Some(::apollo_errors_core::Error::to_debug(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithRedaction>>() {
        return Some(::apollo_errors_core::Error::to_debug(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithRedaction>>() {
        return Some(::apollo_errors_core::Error::to_debug(arc.as_ref()));
    }
    if let Some(box_arc) = error
        .downcast_ref::<Box<std::sync::Arc<ErrorWithRedaction>>>()
    {
        return Some(::apollo_errors_core::Error::to_debug(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithredaction_render_html(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithRedaction>() {
        return Some(::apollo_errors_core::Error::to_html(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithRedaction>>() {
        return Some(::apollo_errors_core::Error::to_html(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithRedaction>>() {
        return Some(::apollo_errors_core::Error::to_html(arc.as_ref()));
    }
    if let Some(box_arc) = error
        .downcast_ref::<Box<std::sync::Arc<ErrorWithRedaction>>>()
    {
        return Some(::apollo_errors_core::Error::to_html(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithredaction_render_graphql(
    error: &(dyn std::error::Error + 'static),
) -> Option<::std::result::Result<serde_json::Value, serde_json::Error>> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithRedaction>() {
        return Some(::apollo_errors_core::Error::to_graphql(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithRedaction>>() {
        return Some(::apollo_errors_core::Error::to_graphql(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithRedaction>>() {
        return Some(::apollo_errors_core::Error::to_graphql(arc.as_ref()));
    }
    if let Some(box_arc) = error
        .downcast_ref::<Box<std::sync::Arc<ErrorWithRedaction>>>()
    {
        return Some(::apollo_errors_core::Error::to_graphql(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithredaction_render_text(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithRedaction>() {
        return Some(::apollo_errors_core::Error::to_text(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithRedaction>>() {
        return Some(::apollo_errors_core::Error::to_text(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithRedaction>>() {
        return Some(::apollo_errors_core::Error::to_text(arc.as_ref()));
    }
    if let Some(box_arc) = error
        .downcast_ref::<Box<std::sync::Arc<ErrorWithRedaction>>>()
    {
        return Some(::apollo_errors_core::Error::to_text(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithredaction_http_status(
    error: &(dyn std::error::Error + 'static),
) -> Option<u16> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithRedaction>() {
        return Some(::apollo_errors_core::Error::http_status(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithRedaction>>() {
        return Some(::apollo_errors_core::Error::http_status(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithRedaction>>() {
        return Some(::apollo_errors_core::Error::http_status(arc.as_ref()));
    }
    if let Some(box_arc) = error
        .downcast_ref::<Box<std::sync::Arc<ErrorWithRedaction>>>()
    {
        return Some(::apollo_errors_core::Error::http_status(box_arc.as_ref().as_ref()));
    }
    None
}
#[::apollo_errors_core::private::linkme::distributed_slice(
    ::apollo_errors_core::private::ERROR_REGISTRY
)]
#[doc(hidden)]
static _APOLLO_ERROR_ERRORWITHREDACTION_REGISTRY_ENTRY: ::apollo_errors_core::ErrorRegistryEntry = ::apollo_errors_core::ErrorRegistryEntry {
    type_id: std::any::TypeId::of::<ErrorWithRedaction>(),
    type_name: "ErrorWithRedaction",
    metadata: &_APOLLO_ERROR_ERRORWITHREDACTION_METADATA,
    render_json: _apollo_error_errorwithredaction_render_json,
    render_debug: _apollo_error_errorwithredaction_render_debug,
    render_html: _apollo_error_errorwithredaction_render_html,
    render_graphql: _apollo_error_errorwithredaction_render_graphql,
    render_text: _apollo_error_errorwithredaction_render_text,
    http_status: _apollo_error_errorwithredaction_http_status,
};
fn main() {}
