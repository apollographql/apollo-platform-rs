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
impl ::apollo_errors::Error for ErrorWithUrl {
    fn to_json(
        &self,
    ) -> ::std::result::Result<
        ::apollo_errors::private::serde_json::Value,
        ::apollo_errors::private::serde_json::Error,
    > {
        match self {
            Self::ConnectionFailed => {
                let code = ::apollo_errors::private::diagnostic_code(self);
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
                                ::serde_json::to_value(&"Database connection failed")
                                    .unwrap(),
                            );
                        object
                    }),
                )
            }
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
                let code = ::apollo_errors::private::diagnostic_code(self);
                let help_html = ::apollo_errors::private::diagnostic_help(self)
                    .map(|h| ::alloc::__export::must_use({
                        ::alloc::fmt::format(
                            format_args!(
                                "<p class=\"error-help\">{0}</p>",
                                ::apollo_errors::private::HtmlEscaped(h),
                            ),
                        )
                    }))
                    .unwrap_or_default();
                let extensions_html = ::std::string::String::new();
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "<div class=\"error\">\n<h3 class=\"error-code\">{0}</h3>\n<p class=\"error-message\">{1}</p>\n{2}{3}\n</div>",
                            ::apollo_errors::private::HtmlEscaped(code),
                            ::apollo_errors::private::HtmlEscaped("Database connection failed",),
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
        ::apollo_errors::private::serde_json::Value,
        ::apollo_errors::private::serde_json::Error,
    > {
        match self {
            Self::ConnectionFailed => {
                let code = ::apollo_errors::private::diagnostic_code(self);
                ::std::result::Result::Ok(
                    ::serde_json::Value::Object({
                        let mut object = ::serde_json::Map::new();
                        let _ = object
                            .insert(
                                ("message").into(),
                                ::serde_json::to_value(&"Database connection failed")
                                    .unwrap(),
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
            Self::ConnectionFailed => {
                let code = ::apollo_errors::private::diagnostic_code(self);
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!("[{0}] {1}", code, "Database connection failed"),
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
static _APOLLO_ERROR_ERRORWITHURL_FIELDS_CONNECTIONFAILED: &[::apollo_errors::private::FieldMetadata] = &[];
static _APOLLO_ERROR_ERRORWITHURL_VARIANTS: &[::apollo_errors::private::VariantMetadata] = &[
    ::apollo_errors::private::VariantMetadata::Regular(::apollo_errors::private::RegularVariantMetadata {
        name: "ConnectionFailed",
        message: "Database connection failed",
        code: "db::connection_failed",
        http_status: 500u16,
        help: None,
        url: Some("https://docs.example.com/errors/db-connection"),
        severity: None,
        fields: _APOLLO_ERROR_ERRORWITHURL_FIELDS_CONNECTIONFAILED,
    }),
];
static _APOLLO_ERROR_ERRORWITHURL_METADATA: ::apollo_errors::private::ErrorMetadata = ::apollo_errors::private::ErrorMetadata {
    type_name: "ErrorWithUrl",
    variants: _APOLLO_ERROR_ERRORWITHURL_VARIANTS,
};
fn _apollo_error_errorwithurl_render_json(
    error: &(dyn std::error::Error + 'static),
) -> Option<
    ::std::result::Result<
        ::apollo_errors::private::serde_json::Value,
        ::apollo_errors::private::serde_json::Error,
    >,
> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithUrl>() {
        return Some(::apollo_errors::Error::to_json(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithUrl>>() {
        return Some(::apollo_errors::Error::to_json(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithUrl>>() {
        return Some(::apollo_errors::Error::to_json(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithUrl>>>() {
        return Some(::apollo_errors::Error::to_json(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithurl_render_debug(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithUrl>() {
        return Some(::apollo_errors::Error::to_debug(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithUrl>>() {
        return Some(::apollo_errors::Error::to_debug(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithUrl>>() {
        return Some(::apollo_errors::Error::to_debug(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithUrl>>>() {
        return Some(::apollo_errors::Error::to_debug(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithurl_render_html(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithUrl>() {
        return Some(::apollo_errors::Error::to_html(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithUrl>>() {
        return Some(::apollo_errors::Error::to_html(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithUrl>>() {
        return Some(::apollo_errors::Error::to_html(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithUrl>>>() {
        return Some(::apollo_errors::Error::to_html(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithurl_render_graphql(
    error: &(dyn std::error::Error + 'static),
) -> Option<
    ::std::result::Result<
        ::apollo_errors::private::serde_json::Value,
        ::apollo_errors::private::serde_json::Error,
    >,
> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithUrl>() {
        return Some(::apollo_errors::Error::to_graphql(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithUrl>>() {
        return Some(::apollo_errors::Error::to_graphql(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithUrl>>() {
        return Some(::apollo_errors::Error::to_graphql(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithUrl>>>() {
        return Some(::apollo_errors::Error::to_graphql(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithurl_render_text(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithUrl>() {
        return Some(::apollo_errors::Error::to_text(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithUrl>>() {
        return Some(::apollo_errors::Error::to_text(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithUrl>>() {
        return Some(::apollo_errors::Error::to_text(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithUrl>>>() {
        return Some(::apollo_errors::Error::to_text(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithurl_http_status(
    error: &(dyn std::error::Error + 'static),
) -> Option<u16> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithUrl>() {
        return Some(::apollo_errors::Error::http_status(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithUrl>>() {
        return Some(::apollo_errors::Error::http_status(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithUrl>>() {
        return Some(::apollo_errors::Error::http_status(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithUrl>>>() {
        return Some(::apollo_errors::Error::http_status(box_arc.as_ref().as_ref()));
    }
    None
}
#[used]
#[unsafe(link_section = "__DATA,__linkmetnI9H1aT,regular,no_dead_strip")]
#[doc(hidden)]
static _APOLLO_ERROR_ERRORWITHURL_REGISTRY_ENTRY: ::apollo_errors::private::ErrorRegistryEntry = {
    #[allow(clippy::no_effect_underscore_binding)]
    unsafe fn __typecheck(_: ::apollo_errors::private::linkme::__private35::Void) {
        #[allow(clippy::ref_option_ref)]
        let __new = || -> fn() -> &'static ::apollo_errors::private::ErrorRegistryEntry {
            || &_APOLLO_ERROR_ERRORWITHURL_REGISTRY_ENTRY
        };
        unsafe {
            ::apollo_errors::private::linkme::DistributedSlice::private_typecheck(
                ::apollo_errors::private::ERROR_REGISTRY,
                __new(),
            );
        }
    }
    ::apollo_errors::private::ErrorRegistryEntry {
        type_id: std::any::TypeId::of::<ErrorWithUrl>(),
        type_name: "ErrorWithUrl",
        metadata: &_APOLLO_ERROR_ERRORWITHURL_METADATA,
        render_json: _apollo_error_errorwithurl_render_json,
        render_debug: _apollo_error_errorwithurl_render_debug,
        render_html: _apollo_error_errorwithurl_render_html,
        render_graphql: _apollo_error_errorwithurl_render_graphql,
        render_text: _apollo_error_errorwithurl_render_text,
        http_status: _apollo_error_errorwithurl_http_status,
    }
};
fn main() {}
