use apollo_errors::Error;
enum ErrorWithFields {
    #[error("Invalid port")]
    #[diagnostic(code(config::invalid_port))]
    InvalidPort { #[extension] port: u16, #[extension] config_file: String },
}
#[automatically_derived]
impl ::std::fmt::Debug for ErrorWithFields {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match self {
            Self::InvalidPort { port, config_file } => {
                let mut debug_struct = f.debug_struct("InvalidPort");
                debug_struct.field("port", port);
                debug_struct.field("config_file", config_file);
                debug_struct.finish()
            }
        }
    }
}
#[automatically_derived]
impl ::std::fmt::Display for ErrorWithFields {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match self {
            Self::InvalidPort { port, config_file } => {
                f.write_fmt(format_args!("Invalid port"))
            }
        }
    }
}
#[automatically_derived]
impl ::std::error::Error for ErrorWithFields {
    fn source(&self) -> ::std::option::Option<&(dyn ::std::error::Error + 'static)> {
        match self {
            Self::InvalidPort { port, config_file } => ::std::option::Option::None,
        }
    }
}
#[automatically_derived]
impl ::miette::Diagnostic for ErrorWithFields {
    fn code<'a>(
        &'a self,
    ) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
        match self {
            Self::InvalidPort { port, config_file } => {
                ::std::option::Option::Some(
                    ::std::boxed::Box::new("CONFIG_INVALID_PORT"),
                )
            }
        }
    }
    fn help<'a>(
        &'a self,
    ) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
        match self {
            Self::InvalidPort { port, config_file } => ::std::option::Option::None,
        }
    }
    fn url<'a>(
        &'a self,
    ) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
        match self {
            Self::InvalidPort { port, config_file } => ::std::option::Option::None,
        }
    }
    fn severity(&self) -> ::std::option::Option<::miette::Severity> {
        match self {
            Self::InvalidPort { port, config_file } => ::std::option::Option::None,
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
            Self::InvalidPort { port, config_file } => ::std::option::Option::None,
        }
    }
    fn diagnostic_source(&self) -> ::std::option::Option<&dyn ::miette::Diagnostic> {
        match self {
            Self::InvalidPort { port, config_file } => ::std::option::Option::None,
        }
    }
    fn source_code(&self) -> ::std::option::Option<&dyn ::miette::SourceCode> {
        match self {
            Self::InvalidPort { port, config_file } => ::std::option::Option::None,
        }
    }
    fn labels(
        &self,
    ) -> ::std::option::Option<
        ::std::boxed::Box<dyn ::std::iter::Iterator<Item = ::miette::LabeledSpan> + '_>,
    > {
        match self {
            Self::InvalidPort { port, config_file } => ::std::option::Option::None,
        }
    }
}
#[automatically_derived]
impl ::apollo_errors_core::Error for ErrorWithFields {
    fn to_json(&self) -> ::std::result::Result<serde_json::Value, serde_json::Error> {
        match self {
            Self::InvalidPort { port, config_file } => {
                let mut obj = (/*ERROR*/);
                if let serde_json::Value::Object(ref mut map) = obj {
                    let (key, value) = (
                        "port",
                        serde_json::to_value(port).unwrap_or(serde_json::Value::Null),
                    );
                    map.insert(key.to_string(), value);
                    let (key, value) = (
                        "configFile",
                        serde_json::to_value(config_file)
                            .unwrap_or(serde_json::Value::Null),
                    );
                    map.insert(key.to_string(), value);
                }
                ::std::result::Result::Ok(obj)
            }
        }
    }
    fn to_debug(&self) -> ::std::string::String {
        match self {
            Self::InvalidPort { port, config_file } => {
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!(
                            "{0} {{ {1} }}", "InvalidPort",
                            [::alloc::__export::must_use({
                            ::alloc::fmt::format(format_args!("{0}: {1}", "port",
                            ::alloc::__export::must_use({
                            ::alloc::fmt::format(format_args!("{0:?}", port)) }),),) }),
                            ::alloc::__export::must_use({
                            ::alloc::fmt::format(format_args!("{0}: {1}", "config_file",
                            ::alloc::__export::must_use({
                            ::alloc::fmt::format(format_args!("{0:?}", config_file))
                            }),),) }),].join(", "),
                        ),
                    )
                })
            }
        }
    }
    fn to_html(&self) -> ::std::string::String {
        match self {
            Self::InvalidPort { port, config_file } => {
                let help_html = ::std::string::String::new();
                let extensions_html = {
                    let mut fields = Vec::new();
                    fields
                        .push(
                            ::alloc::__export::must_use({
                                ::alloc::fmt::format(
                                    format_args!(
                                        "<div class=\"error-field\"><span class=\"field-name\">{0}:</span> <span class=\"field-value\">{1}</span></div>",
                                        "port", ::alloc::__export::must_use({
                                        ::alloc::fmt::format(format_args!("{0}", port)) }),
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
                                        "configFile", ::alloc::__export::must_use({
                                        ::alloc::fmt::format(format_args!("{0}", config_file)) }),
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
                            "CONFIG_INVALID_PORT", "Invalid port", help_html,
                            extensions_html,
                        ),
                    )
                })
            }
        }
    }
    fn to_graphql(&self) -> ::std::result::Result<serde_json::Value, serde_json::Error> {
        match self {
            Self::InvalidPort { port, config_file } => {
                let mut extensions = (/*ERROR*/);
                if let serde_json::Value::Object(ref mut map) = extensions {
                    let (key, value) = (
                        "port",
                        serde_json::to_value(port).unwrap_or(serde_json::Value::Null),
                    );
                    map.insert(key.to_string(), value);
                    let (key, value) = (
                        "configFile",
                        serde_json::to_value(config_file)
                            .unwrap_or(serde_json::Value::Null),
                    );
                    map.insert(key.to_string(), value);
                }
                ::std::result::Result::Ok((/*ERROR*/))
            }
        }
    }
    fn to_text(&self) -> ::std::string::String {
        match self {
            Self::InvalidPort { port, config_file } => {
                ::alloc::__export::must_use({
                    ::alloc::fmt::format(
                        format_args!("[{0}] {1}", "CONFIG_INVALID_PORT", "Invalid port"),
                    )
                })
            }
        }
    }
    fn http_status(&self) -> u16 {
        match self {
            Self::InvalidPort { port, config_file } => 500u16,
        }
    }
}
static _APOLLO_ERROR_ERRORWITHFIELDS_FIELDS_INVALIDPORT: &[::apollo_errors_core::FieldMetadata] = &[
    ::apollo_errors_core::FieldMetadata {
        rust_name: "port",
        output_name: "port",
        ty: "u16",
        is_extension: true,
        redaction: ::apollo_errors_core::RedactionStrategy::None,
    },
    ::apollo_errors_core::FieldMetadata {
        rust_name: "config_file",
        output_name: "configFile",
        ty: "String",
        is_extension: true,
        redaction: ::apollo_errors_core::RedactionStrategy::None,
    },
];
static _APOLLO_ERROR_ERRORWITHFIELDS_VARIANTS: &[::apollo_errors_core::VariantMetadata] = &[
    ::apollo_errors_core::VariantMetadata::Regular(::apollo_errors_core::RegularVariantMetadata {
        name: "InvalidPort",
        message: "Invalid port",
        code: "CONFIG_INVALID_PORT",
        http_status: 500u16,
        help: None,
        url: None,
        severity: None,
        fields: _APOLLO_ERROR_ERRORWITHFIELDS_FIELDS_INVALIDPORT,
    }),
];
static _APOLLO_ERROR_ERRORWITHFIELDS_METADATA: ::apollo_errors_core::ErrorMetadata = ::apollo_errors_core::ErrorMetadata {
    type_name: "ErrorWithFields",
    code_prefix: None,
    variants: _APOLLO_ERROR_ERRORWITHFIELDS_VARIANTS,
};
fn _apollo_error_errorwithfields_render_json(
    error: &(dyn std::error::Error + 'static),
) -> Option<::std::result::Result<serde_json::Value, serde_json::Error>> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithFields>() {
        return Some(::apollo_errors_core::Error::to_json(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithFields>>() {
        return Some(::apollo_errors_core::Error::to_json(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithFields>>() {
        return Some(::apollo_errors_core::Error::to_json(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithFields>>>() {
        return Some(::apollo_errors_core::Error::to_json(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithfields_render_debug(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithFields>() {
        return Some(::apollo_errors_core::Error::to_debug(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithFields>>() {
        return Some(::apollo_errors_core::Error::to_debug(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithFields>>() {
        return Some(::apollo_errors_core::Error::to_debug(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithFields>>>() {
        return Some(::apollo_errors_core::Error::to_debug(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithfields_render_html(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithFields>() {
        return Some(::apollo_errors_core::Error::to_html(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithFields>>() {
        return Some(::apollo_errors_core::Error::to_html(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithFields>>() {
        return Some(::apollo_errors_core::Error::to_html(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithFields>>>() {
        return Some(::apollo_errors_core::Error::to_html(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithfields_render_graphql(
    error: &(dyn std::error::Error + 'static),
) -> Option<::std::result::Result<serde_json::Value, serde_json::Error>> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithFields>() {
        return Some(::apollo_errors_core::Error::to_graphql(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithFields>>() {
        return Some(::apollo_errors_core::Error::to_graphql(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithFields>>() {
        return Some(::apollo_errors_core::Error::to_graphql(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithFields>>>() {
        return Some(::apollo_errors_core::Error::to_graphql(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithfields_render_text(
    error: &(dyn std::error::Error + 'static),
) -> Option<String> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithFields>() {
        return Some(::apollo_errors_core::Error::to_text(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithFields>>() {
        return Some(::apollo_errors_core::Error::to_text(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithFields>>() {
        return Some(::apollo_errors_core::Error::to_text(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithFields>>>() {
        return Some(::apollo_errors_core::Error::to_text(box_arc.as_ref().as_ref()));
    }
    None
}
fn _apollo_error_errorwithfields_http_status(
    error: &(dyn std::error::Error + 'static),
) -> Option<u16> {
    if let Some(concrete) = error.downcast_ref::<ErrorWithFields>() {
        return Some(::apollo_errors_core::Error::http_status(concrete));
    }
    if let Some(boxed) = error.downcast_ref::<Box<ErrorWithFields>>() {
        return Some(::apollo_errors_core::Error::http_status(boxed.as_ref()));
    }
    if let Some(arc) = error.downcast_ref::<std::sync::Arc<ErrorWithFields>>() {
        return Some(::apollo_errors_core::Error::http_status(arc.as_ref()));
    }
    if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<ErrorWithFields>>>() {
        return Some(::apollo_errors_core::Error::http_status(box_arc.as_ref().as_ref()));
    }
    None
}
#[::apollo_errors_core::private::linkme::distributed_slice(
    ::apollo_errors_core::private::ERROR_REGISTRY
)]
#[doc(hidden)]
static _APOLLO_ERROR_ERRORWITHFIELDS_REGISTRY_ENTRY: ::apollo_errors_core::ErrorRegistryEntry = ::apollo_errors_core::ErrorRegistryEntry {
    type_id: std::any::TypeId::of::<ErrorWithFields>(),
    type_name: "ErrorWithFields",
    metadata: &_APOLLO_ERROR_ERRORWITHFIELDS_METADATA,
    render_json: _apollo_error_errorwithfields_render_json,
    render_debug: _apollo_error_errorwithfields_render_debug,
    render_html: _apollo_error_errorwithfields_render_html,
    render_graphql: _apollo_error_errorwithfields_render_graphql,
    render_text: _apollo_error_errorwithfields_render_text,
    http_status: _apollo_error_errorwithfields_http_status,
};
fn main() {}
