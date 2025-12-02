//! Diagnostic error code

/// A diagnostic error code
#[derive(Debug, Clone)]
pub(crate) struct DiagnosticCode {
    /// The path components (e.g., `["config", "invalid_port"]`)
    pub(crate) path: Vec<String>,

    /// The constant name in SCREAMING_SNAKE_CASE (e.g., `"CONFIG_INVALID_PORT"`)
    #[allow(dead_code)]
    pub(crate) constant: String,

    /// The full code with prefix (e.g., `"MY_APP_CONFIG_INVALID_PORT"`)
    pub(crate) full_code: String,
}

impl DiagnosticCode {
    /// Create a new diagnostic code from a path with validation
    ///
    /// # Arguments
    /// * `path` - Path components (e.g., `["config", "invalid_port"]`)
    /// * `code_prefix` - Optional prefix (e.g., `"MY_APP"`)
    ///
    /// # Returns
    /// A validated DiagnosticCode with the constant and full_code computed,
    /// or an error if validation fails
    pub(crate) fn new(path: Vec<String>, code_prefix: Option<&str>) -> syn::Result<Self> {
        // Validate path components
        for component in &path {
            if component.is_empty() {
                return Err(syn::Error::new(
                    proc_macro2::Span::call_site(),
                    "error code path component cannot be empty",
                ));
            }

            // Check that it's a valid identifier
            if !component.chars().all(|c| c.is_alphanumeric() || c == '_') {
                return Err(syn::Error::new(
                    proc_macro2::Span::call_site(),
                    format!("invalid error code component: {component}"),
                ));
            }
        }

        // Convert path to SCREAMING_SNAKE_CASE constant
        let constant = path
            .iter()
            .map(|s| s.to_uppercase())
            .collect::<Vec<_>>()
            .join("_");

        // Add prefix if provided
        let full_code = if let Some(prefix) = code_prefix {
            format!("{}_{}", prefix.to_uppercase(), constant)
        } else {
            constant.clone()
        };

        Ok(Self {
            path,
            constant,
            full_code,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_diagnostic_code_creation() {
        let code =
            DiagnosticCode::new(vec!["config".to_string(), "invalid_port".to_string()], None)
                .unwrap();
        assert_eq!(code.constant, "CONFIG_INVALID_PORT");
        assert_eq!(code.full_code, "CONFIG_INVALID_PORT");

        let code_with_prefix = DiagnosticCode::new(
            vec!["config".to_string(), "invalid_port".to_string()],
            Some("MY_APP"),
        )
        .unwrap();
        assert_eq!(code_with_prefix.constant, "CONFIG_INVALID_PORT");
        assert_eq!(code_with_prefix.full_code, "MY_APP_CONFIG_INVALID_PORT");
    }

    #[test]
    fn test_diagnostic_code_validation() {
        // Empty component should fail
        let result = DiagnosticCode::new(vec![String::new()], None);
        assert!(result.is_err());

        // Invalid characters should fail
        let result = DiagnosticCode::new(vec!["invalid-chars".to_string()], None);
        assert!(result.is_err());

        // Valid components should succeed
        let result = DiagnosticCode::new(vec!["valid_component".to_string()], None);
        assert!(result.is_ok());
    }
}
