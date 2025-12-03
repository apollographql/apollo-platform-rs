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
            Self::Failed { username, password } => {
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
            Self::Failed { username, password } => {
                f.write_fmt(format_args!("Auth failed"))
            }
        }
    }
}
#[automatically_derived]
impl ::std::error::Error for ErrorWithRedaction {
    fn source(&self) -> ::std::option::Option<&(dyn ::std::error::Error + 'static)> {
        match self {
            Self::Failed { username, password } => ::std::option::Option::None,
        }
    }
}
#[automatically_derived]
impl ::miette::Diagnostic for ErrorWithRedaction {
    fn code<'a>(
        &'a self,
    ) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
        match self {
            Self::Failed { username, password } => {
                ::std::option::Option::Some(::std::boxed::Box::new("AUTH_FAILED"))
            }
        }
    }
    fn help<'a>(
        &'a self,
    ) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
        match self {
            Self::Failed { username, password } => ::std::option::Option::None,
        }
    }
    fn url<'a>(
        &'a self,
    ) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
        match self {
            Self::Failed { username, password } => ::std::option::Option::None,
        }
    }
    fn severity(&self) -> ::std::option::Option<::miette::Severity> {
        match self {
            Self::Failed { username, password } => ::std::option::Option::None,
        }
    }
    fn related<'a>(
        &'a self,
    ) -> ::std::option::Option<
        ::std::boxed::Box<
            dyn ::std::iter::Iterator<Item = &'a dyn ::miette::Diagnostic> + 'a,
        >,
    > {
        match self {
            Self::Failed { username, password } => ::std::option::Option::None,
        }
    }
    fn diagnostic_source(&self) -> ::std::option::Option<&dyn ::miette::Diagnostic> {
        match self {
            Self::Failed { username, password } => ::std::option::Option::None,
        }
    }
    fn source_code(&self) -> ::std::option::Option<&dyn ::miette::SourceCode> {
        match self {
            Self::Failed { username, password } => ::std::option::Option::None,
        }
    }
    fn labels(
        &self,
    ) -> ::std::option::Option<
        ::std::boxed::Box<dyn ::std::iter::Iterator<Item = ::miette::LabeledSpan> + '_>,
    > {
        match self {
            Self::Failed { username, password } => ::std::option::Option::None,
        }
    }
}
#[automatically_derived]
impl ::apollo_errors_core::Error for ErrorWithRedaction {
    fn to_json(&self) -> ::std::result::Result<serde_json::Value, serde_json::Error> {
        match self {
            Self::Failed { username, password } => {
                let mut obj = (/*ERROR*/);
                if let serde_json::Value::Object(ref mut map) = obj {
                    let (key, value) = (
                        "username",
                        serde_json::to_value(username).unwrap_or(serde_json::Value::Null),
                    );
                    map.insert(key.to_string(), value);
                    let (key, value) = (
                        "password",
                        serde_json::Value::String(
                            ::apollo_errors_core::private::redact_value(
                                &password.to_string(),
                                ::apollo_errors_core::RedactionStrategy::Fixed(4usize),
                            ),
                        ),
                    );
                    map.insert(key.to_string(), value);
                }
                ::std::result::Result::Ok(obj)
            }
        }
    }
    fn to_debug(&self) -> ::std::string::String {
        match self {
            Self::Failed { username, password } => {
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
            Self::Failed { username, password } => {
                let help_html = ::std::string::String::new();
                let extensions_html = {
                    let mut fields = Vec::new();
                    fields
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
                    fields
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
                                "\n<div class=\"error-extensions\">\n{0}\n</div>", fields
                                .join("\n"),
                            ),
                        )
                    })
                };
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "<div class=\"error\">\n<h3 class=\"error-code\">{0}</h3>\n<p class=\"error-message\">{1}</p>\n{2}{3}\n</div>",
                            "AUTH_FAILED", "Auth failed", help_html, extensions_html,
                        ),
                    )
                })
            }
        }
    }
    fn to_graphql(&self) -> ::std::result::Result<serde_json::Value, serde_json::Error> {
        match self {
            Self::Failed { username, password } => {
                let mut extensions = (/*ERROR*/);
                if let serde_json::Value::Object(ref mut map) = extensions {
                    let (key, value) = (
                        "username",
                        serde_json::to_value(username).unwrap_or(serde_json::Value::Null),
                    );
                    map.insert(key.to_string(), value);
                    let (key, value) = (
                        "password",
                        serde_json::Value::String(
                            ::apollo_errors_core::private::redact_value(
                                &password.to_string(),
                                ::apollo_errors_core::RedactionStrategy::Fixed(4usize),
                            ),
                        ),
                    );
                    map.insert(key.to_string(), value);
                }
                ::std::result::Result::Ok((/*ERROR*/))
            }
        }
    }
    fn to_text(&self) -> ::std::string::String {
        match self {
            Self::Failed { username, password } => {
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!("[{0}] {1}", "AUTH_FAILED", "Auth failed"),
                    )
                })
            }
        }
    }
    fn http_status(&self) -> u16 {
        match self {
            Self::Failed { username, password } => 500u16,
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
    code_prefix: None,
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
