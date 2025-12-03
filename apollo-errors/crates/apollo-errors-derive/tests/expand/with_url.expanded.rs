use apollo_errors::Error;
enum ErrorWithUrl {
    #[error("Database connection failed")]
    #[diagnostic(
        code(db::connection_failed),
        url("https://docs.example.com/errors/db-connection")
    )]
    ConnectionFailed,
}
#[automatically_derived]
impl ::std::fmt::Debug for ErrorWithUrl {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match self {
            Self::ConnectionFailed => f.debug_tuple("ConnectionFailed").finish(),
        }
    }
}
#[automatically_derived]
impl ::std::fmt::Display for ErrorWithUrl {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match self {
            Self::ConnectionFailed => {
                f.write_fmt(format_args!("Database connection failed"))
            }
        }
    }
}
#[automatically_derived]
impl ::std::error::Error for ErrorWithUrl {
    fn source(&self) -> ::std::option::Option<&(dyn ::std::error::Error + 'static)> {
        match self {
            Self::ConnectionFailed => ::std::option::Option::None,
        }
    }
}
#[automatically_derived]
impl ::miette::Diagnostic for ErrorWithUrl {
    fn code<'a>(
        &'a self,
    ) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
        match self {
            Self::ConnectionFailed => {
                ::std::option::Option::Some(
                    ::std::boxed::Box::new("DB_CONNECTION_FAILED"),
                )
            }
        }
    }
    fn help<'a>(
        &'a self,
    ) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
        match self {
            Self::ConnectionFailed => ::std::option::Option::None,
        }
    }
    fn url<'a>(
        &'a self,
    ) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
        match self {
            Self::ConnectionFailed => {
                ::std::option::Option::Some(
                    ::std::boxed::Box::new(
                        "https://docs.example.com/errors/db-connection",
                    ),
                )
            }
        }
    }
    fn severity(&self) -> ::std::option::Option<::miette::Severity> {
        match self {
            Self::ConnectionFailed => ::std::option::Option::None,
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
            Self::ConnectionFailed => ::std::option::Option::None,
        }
    }
    fn diagnostic_source(&self) -> ::std::option::Option<&dyn ::miette::Diagnostic> {
        match self {
            Self::ConnectionFailed => ::std::option::Option::None,
        }
    }
    fn source_code(&self) -> ::std::option::Option<&dyn ::miette::SourceCode> {
        match self {
            Self::ConnectionFailed => ::std::option::Option::None,
        }
    }
    fn labels(
        &self,
    ) -> ::std::option::Option<
        ::std::boxed::Box<dyn ::std::iter::Iterator<Item = ::miette::LabeledSpan> + '_>,
    > {
        match self {
            Self::ConnectionFailed => ::std::option::Option::None,
        }
    }
}
#[automatically_derived]
impl ::apollo_errors_core::Error for ErrorWithUrl {
    fn to_json(&self) -> ::std::result::Result<serde_json::Value, serde_json::Error> {
        match self {
            Self::ConnectionFailed => ::std::result::Result::Ok((/*ERROR*/)),
        }
    }
    fn to_debug(&self) -> ::std::string::String {
        match self {
            Self::ConnectionFailed => {
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(format_args!("{0}", "ConnectionFailed"))
                })
            }
        }
    }
    fn to_html(&self) -> ::std::string::String {
        match self {
            Self::ConnectionFailed => {
                let help_html = ::std::string::String::new();
                let extensions_html = ::std::string::String::new();
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "<div class=\"error\">\n<h3 class=\"error-code\">{0}</h3>\n<p class=\"error-message\">{1}</p>\n{2}{3}\n</div>",
                            "DB_CONNECTION_FAILED", "Database connection failed",
                            help_html, extensions_html,
                        ),
                    )
                })
            }
        }
    }
    fn to_graphql(&self) -> ::std::result::Result<serde_json::Value, serde_json::Error> {
        match self {
            Self::ConnectionFailed => ::std::result::Result::Ok((/*ERROR*/)),
        }
    }
    fn to_text(&self) -> ::std::string::String {
        match self {
            Self::ConnectionFailed => {
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "[{0}] {1}", "DB_CONNECTION_FAILED",
                            "Database connection failed",
                        ),
                    )
                })
            }
        }
    }
    fn http_status(&self) -> u16 {
        match self {
            Self::ConnectionFailed => 500u16,
        }
    }
}
static _APOLLO_ERROR_ERRORWITHURL_FIELDS_CONNECTIONFAILED: &[::apollo_errors_core::FieldMetadata] = &[];
static _APOLLO_ERROR_ERRORWITHURL_VARIANTS: &[::apollo_errors_core::VariantMetadata] = &[
    ::apollo_errors_core::VariantMetadata::Regular(::apollo_errors_core::RegularVariantMetadata {
        name: "ConnectionFailed",
        message: "Database connection failed",
        code: "DB_CONNECTION_FAILED",
        http_status: 500u16,
        help: None,
        url: Some("https://docs.example.com/errors/db-connection"),
        severity: None,
        fields: _APOLLO_ERROR_ERRORWITHURL_FIELDS_CONNECTIONFAILED,
    }),
];
static _APOLLO_ERROR_ERRORWITHURL_METADATA: ::apollo_errors_core::ErrorMetadata = ::apollo_errors_core::ErrorMetadata {
    type_name: "ErrorWithUrl",
    code_prefix: None,
    variants: _APOLLO_ERROR_ERRORWITHURL_VARIANTS,
};
fn _apollo_error_errorwithurl_render_json(
    error: &(dyn std::error::Error + 'static),
) -> Option<::std::result::Result<serde_json::Value, serde_json::Error>> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithUrl>() {
        return Some(::apollo_errors_core::Error::to_json(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithUrl>>() {
        return Some(::apollo_errors_core::Error::to_json(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithUrl>>() {
        return Some(::apollo_errors_core::Error::to_json(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithUrl>>>() {
        return Some(::apollo_errors_core::Error::to_json(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithurl_render_debug(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithUrl>() {
        return Some(::apollo_errors_core::Error::to_debug(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithUrl>>() {
        return Some(::apollo_errors_core::Error::to_debug(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithUrl>>() {
        return Some(::apollo_errors_core::Error::to_debug(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithUrl>>>() {
        return Some(::apollo_errors_core::Error::to_debug(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithurl_render_html(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithUrl>() {
        return Some(::apollo_errors_core::Error::to_html(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithUrl>>() {
        return Some(::apollo_errors_core::Error::to_html(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithUrl>>() {
        return Some(::apollo_errors_core::Error::to_html(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithUrl>>>() {
        return Some(::apollo_errors_core::Error::to_html(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithurl_render_graphql(
    error: &(dyn std::error::Error + 'static),
) -> Option<::std::result::Result<serde_json::Value, serde_json::Error>> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithUrl>() {
        return Some(::apollo_errors_core::Error::to_graphql(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithUrl>>() {
        return Some(::apollo_errors_core::Error::to_graphql(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithUrl>>() {
        return Some(::apollo_errors_core::Error::to_graphql(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithUrl>>>() {
        return Some(::apollo_errors_core::Error::to_graphql(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithurl_render_text(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithUrl>() {
        return Some(::apollo_errors_core::Error::to_text(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithUrl>>() {
        return Some(::apollo_errors_core::Error::to_text(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithUrl>>() {
        return Some(::apollo_errors_core::Error::to_text(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithUrl>>>() {
        return Some(::apollo_errors_core::Error::to_text(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithurl_http_status(
    error: &(dyn std::error::Error + 'static),
) -> Option<u16> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithUrl>() {
        return Some(::apollo_errors_core::Error::http_status(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithUrl>>() {
        return Some(::apollo_errors_core::Error::http_status(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithUrl>>() {
        return Some(::apollo_errors_core::Error::http_status(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithUrl>>>() {
        return Some(::apollo_errors_core::Error::http_status(box_arc.as_ref().as_ref()));
    }
    None
}
#[::apollo_errors_core::private::linkme::distributed_slice(
    ::apollo_errors_core::private::ERROR_REGISTRY
)]
#[doc(hidden)]
static _APOLLO_ERROR_ERRORWITHURL_REGISTRY_ENTRY: ::apollo_errors_core::ErrorRegistryEntry = ::apollo_errors_core::ErrorRegistryEntry {
    type_id: std::any::TypeId::of::<ErrorWithUrl>(),
    type_name: "ErrorWithUrl",
    metadata: &_APOLLO_ERROR_ERRORWITHURL_METADATA,
    render_json: _apollo_error_errorwithurl_render_json,
    render_debug: _apollo_error_errorwithurl_render_debug,
    render_html: _apollo_error_errorwithurl_render_html,
    render_graphql: _apollo_error_errorwithurl_render_graphql,
    render_text: _apollo_error_errorwithurl_render_text,
    http_status: _apollo_error_errorwithurl_http_status,
};
fn main() {}
