use apollo_errors::Error;
enum ErrorWithHelp {
    #[error("Invalid configuration")]
    #[diagnostic(
        code(config::invalid),
        help("Check your configuration file for syntax errors")
    )]
    InvalidConfig,
}
#[automatically_derived]
impl ::std::fmt::Debug for ErrorWithHelp {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match self {
            Self::InvalidConfig => f.debug_tuple("InvalidConfig").finish(),
        }
    }
}
#[automatically_derived]
impl ::std::fmt::Display for ErrorWithHelp {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match self {
            Self::InvalidConfig => f.write_fmt(format_args!("Invalid configuration")),
        }
    }
}
#[automatically_derived]
impl ::std::error::Error for ErrorWithHelp {
    fn source(&self) -> ::std::option::Option<&(dyn ::std::error::Error + 'static)> {
        match self {
            Self::InvalidConfig => ::std::option::Option::None,
        }
    }
}
#[automatically_derived]
impl ::miette::Diagnostic for ErrorWithHelp {
    fn code<'a>(
        &'a self,
    ) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
        match self {
            Self::InvalidConfig => {
                ::std::option::Option::Some(::std::boxed::Box::new("CONFIG_INVALID"))
            }
        }
    }
    fn help<'a>(
        &'a self,
    ) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
        match self {
            Self::InvalidConfig => {
                ::std::option::Option::Some(
                    ::std::boxed::Box::new(
                        "Check your configuration file for syntax errors",
                    ),
                )
            }
        }
    }
    fn url<'a>(
        &'a self,
    ) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
        match self {
            Self::InvalidConfig => ::std::option::Option::None,
        }
    }
    fn severity(&self) -> ::std::option::Option<::miette::Severity> {
        match self {
            Self::InvalidConfig => ::std::option::Option::None,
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
            Self::InvalidConfig => ::std::option::Option::None,
        }
    }
    fn diagnostic_source(&self) -> ::std::option::Option<&dyn ::miette::Diagnostic> {
        match self {
            Self::InvalidConfig => ::std::option::Option::None,
        }
    }
    fn source_code(&self) -> ::std::option::Option<&dyn ::miette::SourceCode> {
        match self {
            Self::InvalidConfig => ::std::option::Option::None,
        }
    }
    fn labels(
        &self,
    ) -> ::std::option::Option<
        ::std::boxed::Box<dyn ::std::iter::Iterator<Item = ::miette::LabeledSpan> + '_>,
    > {
        match self {
            Self::InvalidConfig => ::std::option::Option::None,
        }
    }
}
#[automatically_derived]
impl ::apollo_errors_core::Error for ErrorWithHelp {
    fn to_json(&self) -> ::std::result::Result<serde_json::Value, serde_json::Error> {
        match self {
            Self::InvalidConfig => ::std::result::Result::Ok((/*ERROR*/)),
        }
    }
    fn to_debug(&self) -> ::std::string::String {
        match self {
            Self::InvalidConfig => {
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(format_args!("{0}", "InvalidConfig"))
                })
            }
        }
    }
    fn to_html(&self) -> ::std::string::String {
        match self {
            Self::InvalidConfig => {
                let help_html = ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "<p class=\"error-help\">{0}</p>",
                            "Check your configuration file for syntax errors",
                        ),
                    )
                });
                let extensions_html = ::std::string::String::new();
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "<div class=\"error\">\n<h3 class=\"error-code\">{0}</h3>\n<p class=\"error-message\">{1}</p>\n{2}{3}\n</div>",
                            "CONFIG_INVALID", "Invalid configuration", help_html,
                            extensions_html,
                        ),
                    )
                })
            }
        }
    }
    fn to_graphql(&self) -> ::std::result::Result<serde_json::Value, serde_json::Error> {
        match self {
            Self::InvalidConfig => ::std::result::Result::Ok((/*ERROR*/)),
        }
    }
    fn to_text(&self) -> ::std::string::String {
        match self {
            Self::InvalidConfig => {
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "[{0}] {1}", "CONFIG_INVALID", "Invalid configuration",
                        ),
                    )
                })
            }
        }
    }
    fn http_status(&self) -> u16 {
        match self {
            Self::InvalidConfig => 500u16,
        }
    }
}
static _APOLLO_ERROR_ERRORWITHHELP_FIELDS_INVALIDCONFIG: &[::apollo_errors_core::FieldMetadata] = &[];
static _APOLLO_ERROR_ERRORWITHHELP_VARIANTS: &[::apollo_errors_core::VariantMetadata] = &[
    ::apollo_errors_core::VariantMetadata::Regular(::apollo_errors_core::RegularVariantMetadata {
        name: "InvalidConfig",
        message: "Invalid configuration",
        code: "CONFIG_INVALID",
        http_status: 500u16,
        help: Some("Check your configuration file for syntax errors"),
        url: None,
        severity: None,
        fields: _APOLLO_ERROR_ERRORWITHHELP_FIELDS_INVALIDCONFIG,
    }),
];
static _APOLLO_ERROR_ERRORWITHHELP_METADATA: ::apollo_errors_core::ErrorMetadata = ::apollo_errors_core::ErrorMetadata {
    type_name: "ErrorWithHelp",
    code_prefix: None,
    variants: _APOLLO_ERROR_ERRORWITHHELP_VARIANTS,
};
fn _apollo_error_errorwithhelp_render_json(
    error: &(dyn std::error::Error + 'static),
) -> Option<::std::result::Result<serde_json::Value, serde_json::Error>> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithHelp>() {
        return Some(::apollo_errors_core::Error::to_json(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithHelp>>() {
        return Some(::apollo_errors_core::Error::to_json(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithHelp>>() {
        return Some(::apollo_errors_core::Error::to_json(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithHelp>>>() {
        return Some(::apollo_errors_core::Error::to_json(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithhelp_render_debug(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithHelp>() {
        return Some(::apollo_errors_core::Error::to_debug(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithHelp>>() {
        return Some(::apollo_errors_core::Error::to_debug(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithHelp>>() {
        return Some(::apollo_errors_core::Error::to_debug(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithHelp>>>() {
        return Some(::apollo_errors_core::Error::to_debug(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithhelp_render_html(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithHelp>() {
        return Some(::apollo_errors_core::Error::to_html(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithHelp>>() {
        return Some(::apollo_errors_core::Error::to_html(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithHelp>>() {
        return Some(::apollo_errors_core::Error::to_html(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithHelp>>>() {
        return Some(::apollo_errors_core::Error::to_html(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithhelp_render_graphql(
    error: &(dyn std::error::Error + 'static),
) -> Option<::std::result::Result<serde_json::Value, serde_json::Error>> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithHelp>() {
        return Some(::apollo_errors_core::Error::to_graphql(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithHelp>>() {
        return Some(::apollo_errors_core::Error::to_graphql(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithHelp>>() {
        return Some(::apollo_errors_core::Error::to_graphql(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithHelp>>>() {
        return Some(::apollo_errors_core::Error::to_graphql(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithhelp_render_text(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithHelp>() {
        return Some(::apollo_errors_core::Error::to_text(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithHelp>>() {
        return Some(::apollo_errors_core::Error::to_text(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithHelp>>() {
        return Some(::apollo_errors_core::Error::to_text(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithHelp>>>() {
        return Some(::apollo_errors_core::Error::to_text(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithhelp_http_status(
    error: &(dyn std::error::Error + 'static),
) -> Option<u16> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithHelp>() {
        return Some(::apollo_errors_core::Error::http_status(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithHelp>>() {
        return Some(::apollo_errors_core::Error::http_status(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithHelp>>() {
        return Some(::apollo_errors_core::Error::http_status(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithHelp>>>() {
        return Some(::apollo_errors_core::Error::http_status(box_arc.as_ref().as_ref()));
    }
    None
}
#[::apollo_errors_core::private::linkme::distributed_slice(
    ::apollo_errors_core::private::ERROR_REGISTRY
)]
#[doc(hidden)]
static _APOLLO_ERROR_ERRORWITHHELP_REGISTRY_ENTRY: ::apollo_errors_core::ErrorRegistryEntry = ::apollo_errors_core::ErrorRegistryEntry {
    type_id: std::any::TypeId::of::<ErrorWithHelp>(),
    type_name: "ErrorWithHelp",
    metadata: &_APOLLO_ERROR_ERRORWITHHELP_METADATA,
    render_json: _apollo_error_errorwithhelp_render_json,
    render_debug: _apollo_error_errorwithhelp_render_debug,
    render_html: _apollo_error_errorwithhelp_render_html,
    render_graphql: _apollo_error_errorwithhelp_render_graphql,
    render_text: _apollo_error_errorwithhelp_render_text,
    http_status: _apollo_error_errorwithhelp_http_status,
};
fn main() {}
