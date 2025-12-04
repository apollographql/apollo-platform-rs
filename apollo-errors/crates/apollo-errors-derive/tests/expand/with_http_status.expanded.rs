use apollo_errors::Error;
enum ErrorWithHttpStatus {
    #[error("Resource not found")]
    #[diagnostic(code(resource::not_found))]
    #[http_status(404)]
    NotFound,
    #[error("Unauthorized access")]
    #[diagnostic(code(auth::unauthorized))]
    #[http_status(401)]
    Unauthorized,
    #[error("Internal server error")]
    #[diagnostic(code(server::internal))]
    InternalError,
}
#[automatically_derived]
impl ::core::fmt::Debug for ErrorWithHttpStatus {
    #[inline]
    fn fmt(&self, f: &mut ::core::fmt::Formatter) -> ::core::fmt::Result {
        ::core::fmt::Formatter::write_str(
            f,
            match self {
                ErrorWithHttpStatus::NotFound => "NotFound",
                ErrorWithHttpStatus::Unauthorized => "Unauthorized",
                ErrorWithHttpStatus::InternalError => "InternalError",
            },
        )
    }
}
#[automatically_derived]
impl ::std::fmt::Display for ErrorWithHttpStatus {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match self {
            Self::NotFound => f.write_fmt(format_args!("Resource not found")),
            Self::Unauthorized => f.write_fmt(format_args!("Unauthorized access")),
            Self::InternalError => f.write_fmt(format_args!("Internal server error")),
        }
    }
}
#[automatically_derived]
impl ::std::error::Error for ErrorWithHttpStatus {
    fn source(&self) -> ::std::option::Option<&(dyn ::std::error::Error + 'static)> {
        match self {
            Self::NotFound => ::std::option::Option::None,
            Self::Unauthorized => ::std::option::Option::None,
            Self::InternalError => ::std::option::Option::None,
        }
    }
}
#[automatically_derived]
impl ::miette::Diagnostic for ErrorWithHttpStatus {
    fn code<'a>(
        &'a self,
    ) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
        match self {
            Self::NotFound => {
                ::std::option::Option::Some(::std::boxed::Box::new("RESOURCE_NOT_FOUND"))
            }
            Self::Unauthorized => {
                ::std::option::Option::Some(::std::boxed::Box::new("AUTH_UNAUTHORIZED"))
            }
            Self::InternalError => {
                ::std::option::Option::Some(::std::boxed::Box::new("SERVER_INTERNAL"))
            }
        }
    }
    fn help<'a>(
        &'a self,
    ) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
        match self {
            Self::NotFound => ::std::option::Option::None,
            Self::Unauthorized => ::std::option::Option::None,
            Self::InternalError => ::std::option::Option::None,
        }
    }
    fn url<'a>(
        &'a self,
    ) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
        match self {
            Self::NotFound => ::std::option::Option::None,
            Self::Unauthorized => ::std::option::Option::None,
            Self::InternalError => ::std::option::Option::None,
        }
    }
    fn severity(&self) -> ::std::option::Option<::miette::Severity> {
        match self {
            Self::NotFound => ::std::option::Option::None,
            Self::Unauthorized => ::std::option::Option::None,
            Self::InternalError => ::std::option::Option::None,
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
            Self::NotFound => ::std::option::Option::None,
            Self::Unauthorized => ::std::option::Option::None,
            Self::InternalError => ::std::option::Option::None,
        }
    }
    fn diagnostic_source(&self) -> ::std::option::Option<&dyn ::miette::Diagnostic> {
        match self {
            Self::NotFound => ::std::option::Option::None,
            Self::Unauthorized => ::std::option::Option::None,
            Self::InternalError => ::std::option::Option::None,
        }
    }
    fn source_code(&self) -> ::std::option::Option<&dyn ::miette::SourceCode> {
        match self {
            Self::NotFound => ::std::option::Option::None,
            Self::Unauthorized => ::std::option::Option::None,
            Self::InternalError => ::std::option::Option::None,
        }
    }
    fn labels(
        &self,
    ) -> ::std::option::Option<
        ::std::boxed::Box<dyn ::std::iter::Iterator<Item = ::miette::LabeledSpan> + '_>,
    > {
        match self {
            Self::NotFound => ::std::option::Option::None,
            Self::Unauthorized => ::std::option::Option::None,
            Self::InternalError => ::std::option::Option::None,
        }
    }
}
#[automatically_derived]
impl ::apollo_errors_core::Error for ErrorWithHttpStatus {
    fn to_json(&self) -> ::std::result::Result<serde_json::Value, serde_json::Error> {
        match self {
            Self::NotFound => ::std::result::Result::Ok((/*ERROR*/)),
            Self::Unauthorized => ::std::result::Result::Ok((/*ERROR*/)),
            Self::InternalError => ::std::result::Result::Ok((/*ERROR*/)),
        }
    }
    fn to_debug(&self) -> ::std::string::String {
        match self {
            Self::NotFound => {
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(format_args!("{0}", "NotFound"))
                })
            }
            Self::Unauthorized => {
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(format_args!("{0}", "Unauthorized"))
                })
            }
            Self::InternalError => {
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(format_args!("{0}", "InternalError"))
                })
            }
        }
    }
    fn to_html(&self) -> ::std::string::String {
        match self {
            Self::NotFound => {
                let help_html = ::std::string::String::new();
                let extensions_html = ::std::string::String::new();
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "<div class=\"error\">\n<h3 class=\"error-code\">{0}</h3>\n<p class=\"error-message\">{1}</p>\n{2}{3}\n</div>",
                            "RESOURCE_NOT_FOUND", "Resource not found", help_html,
                            extensions_html,
                        ),
                    )
                })
            }
            Self::Unauthorized => {
                let help_html = ::std::string::String::new();
                let extensions_html = ::std::string::String::new();
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "<div class=\"error\">\n<h3 class=\"error-code\">{0}</h3>\n<p class=\"error-message\">{1}</p>\n{2}{3}\n</div>",
                            "AUTH_UNAUTHORIZED", "Unauthorized access", help_html,
                            extensions_html,
                        ),
                    )
                })
            }
            Self::InternalError => {
                let help_html = ::std::string::String::new();
                let extensions_html = ::std::string::String::new();
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "<div class=\"error\">\n<h3 class=\"error-code\">{0}</h3>\n<p class=\"error-message\">{1}</p>\n{2}{3}\n</div>",
                            "SERVER_INTERNAL", "Internal server error", help_html,
                            extensions_html,
                        ),
                    )
                })
            }
        }
    }
    fn to_graphql(&self) -> ::std::result::Result<serde_json::Value, serde_json::Error> {
        match self {
            Self::NotFound => ::std::result::Result::Ok((/*ERROR*/)),
            Self::Unauthorized => ::std::result::Result::Ok((/*ERROR*/)),
            Self::InternalError => ::std::result::Result::Ok((/*ERROR*/)),
        }
    }
    fn to_text(&self) -> ::std::string::String {
        match self {
            Self::NotFound => {
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "[{0}] {1}", "RESOURCE_NOT_FOUND", "Resource not found",
                        ),
                    )
                })
            }
            Self::Unauthorized => {
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "[{0}] {1}", "AUTH_UNAUTHORIZED", "Unauthorized access",
                        ),
                    )
                })
            }
            Self::InternalError => {
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "[{0}] {1}", "SERVER_INTERNAL", "Internal server error",
                        ),
                    )
                })
            }
        }
    }
    fn http_status(&self) -> u16 {
        match self {
            Self::NotFound => 404u16,
            Self::Unauthorized => 401u16,
            Self::InternalError => 500u16,
        }
    }
}
static _APOLLO_ERROR_ERRORWITHHTTPSTATUS_FIELDS_NOTFOUND: &[::apollo_errors_core::FieldMetadata] = &[];
static _APOLLO_ERROR_ERRORWITHHTTPSTATUS_FIELDS_UNAUTHORIZED: &[::apollo_errors_core::FieldMetadata] = &[];
static _APOLLO_ERROR_ERRORWITHHTTPSTATUS_FIELDS_INTERNALERROR: &[::apollo_errors_core::FieldMetadata] = &[];
static _APOLLO_ERROR_ERRORWITHHTTPSTATUS_VARIANTS: &[::apollo_errors_core::VariantMetadata] = &[
    ::apollo_errors_core::VariantMetadata::Regular(::apollo_errors_core::RegularVariantMetadata {
        name: "NotFound",
        message: "Resource not found",
        code: "RESOURCE_NOT_FOUND",
        http_status: 404u16,
        help: None,
        url: None,
        severity: None,
        fields: _APOLLO_ERROR_ERRORWITHHTTPSTATUS_FIELDS_NOTFOUND,
    }),
    ::apollo_errors_core::VariantMetadata::Regular(::apollo_errors_core::RegularVariantMetadata {
        name: "Unauthorized",
        message: "Unauthorized access",
        code: "AUTH_UNAUTHORIZED",
        http_status: 401u16,
        help: None,
        url: None,
        severity: None,
        fields: _APOLLO_ERROR_ERRORWITHHTTPSTATUS_FIELDS_UNAUTHORIZED,
    }),
    ::apollo_errors_core::VariantMetadata::Regular(::apollo_errors_core::RegularVariantMetadata {
        name: "InternalError",
        message: "Internal server error",
        code: "SERVER_INTERNAL",
        http_status: 500u16,
        help: None,
        url: None,
        severity: None,
        fields: _APOLLO_ERROR_ERRORWITHHTTPSTATUS_FIELDS_INTERNALERROR,
    }),
];
static _APOLLO_ERROR_ERRORWITHHTTPSTATUS_METADATA: ::apollo_errors_core::ErrorMetadata = ::apollo_errors_core::ErrorMetadata {
    type_name: "ErrorWithHttpStatus",
    code_prefix: None,
    variants: _APOLLO_ERROR_ERRORWITHHTTPSTATUS_VARIANTS,
};
fn _apollo_error_errorwithhttpstatus_render_json(
    error: &(dyn std::error::Error + 'static),
) -> Option<::std::result::Result<serde_json::Value, serde_json::Error>> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithHttpStatus>() {
        return Some(::apollo_errors_core::Error::to_json(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithHttpStatus>>() {
        return Some(::apollo_errors_core::Error::to_json(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithHttpStatus>>() {
        return Some(::apollo_errors_core::Error::to_json(arc.as_ref()));
    }
    if let Some(box_arc) = error
        .downcast_ref::<Box<std::sync::Arc<ErrorWithHttpStatus>>>()
    {
        return Some(::apollo_errors_core::Error::to_json(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithhttpstatus_render_debug(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithHttpStatus>() {
        return Some(::apollo_errors_core::Error::to_debug(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithHttpStatus>>() {
        return Some(::apollo_errors_core::Error::to_debug(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithHttpStatus>>() {
        return Some(::apollo_errors_core::Error::to_debug(arc.as_ref()));
    }
    if let Some(box_arc) = error
        .downcast_ref::<Box<std::sync::Arc<ErrorWithHttpStatus>>>()
    {
        return Some(::apollo_errors_core::Error::to_debug(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithhttpstatus_render_html(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithHttpStatus>() {
        return Some(::apollo_errors_core::Error::to_html(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithHttpStatus>>() {
        return Some(::apollo_errors_core::Error::to_html(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithHttpStatus>>() {
        return Some(::apollo_errors_core::Error::to_html(arc.as_ref()));
    }
    if let Some(box_arc) = error
        .downcast_ref::<Box<std::sync::Arc<ErrorWithHttpStatus>>>()
    {
        return Some(::apollo_errors_core::Error::to_html(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithhttpstatus_render_graphql(
    error: &(dyn std::error::Error + 'static),
) -> Option<::std::result::Result<serde_json::Value, serde_json::Error>> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithHttpStatus>() {
        return Some(::apollo_errors_core::Error::to_graphql(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithHttpStatus>>() {
        return Some(::apollo_errors_core::Error::to_graphql(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithHttpStatus>>() {
        return Some(::apollo_errors_core::Error::to_graphql(arc.as_ref()));
    }
    if let Some(box_arc) = error
        .downcast_ref::<Box<std::sync::Arc<ErrorWithHttpStatus>>>()
    {
        return Some(::apollo_errors_core::Error::to_graphql(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithhttpstatus_render_text(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithHttpStatus>() {
        return Some(::apollo_errors_core::Error::to_text(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithHttpStatus>>() {
        return Some(::apollo_errors_core::Error::to_text(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithHttpStatus>>() {
        return Some(::apollo_errors_core::Error::to_text(arc.as_ref()));
    }
    if let Some(box_arc) = error
        .downcast_ref::<Box<std::sync::Arc<ErrorWithHttpStatus>>>()
    {
        return Some(::apollo_errors_core::Error::to_text(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithhttpstatus_http_status(
    error: &(dyn std::error::Error + 'static),
) -> Option<u16> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithHttpStatus>() {
        return Some(::apollo_errors_core::Error::http_status(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithHttpStatus>>() {
        return Some(::apollo_errors_core::Error::http_status(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithHttpStatus>>() {
        return Some(::apollo_errors_core::Error::http_status(arc.as_ref()));
    }
    if let Some(box_arc) = error
        .downcast_ref::<Box<std::sync::Arc<ErrorWithHttpStatus>>>()
    {
        return Some(::apollo_errors_core::Error::http_status(box_arc.as_ref().as_ref()));
    }
    None
}
#[::apollo_errors_core::private::linkme::distributed_slice(
    ::apollo_errors_core::private::ERROR_REGISTRY
)]
#[doc(hidden)]
static _APOLLO_ERROR_ERRORWITHHTTPSTATUS_REGISTRY_ENTRY: ::apollo_errors_core::ErrorRegistryEntry = ::apollo_errors_core::ErrorRegistryEntry {
    type_id: std::any::TypeId::of::<ErrorWithHttpStatus>(),
    type_name: "ErrorWithHttpStatus",
    metadata: &_APOLLO_ERROR_ERRORWITHHTTPSTATUS_METADATA,
    render_json: _apollo_error_errorwithhttpstatus_render_json,
    render_debug: _apollo_error_errorwithhttpstatus_render_debug,
    render_html: _apollo_error_errorwithhttpstatus_render_html,
    render_graphql: _apollo_error_errorwithhttpstatus_render_graphql,
    render_text: _apollo_error_errorwithhttpstatus_render_text,
    http_status: _apollo_error_errorwithhttpstatus_http_status,
};
fn main() {}
