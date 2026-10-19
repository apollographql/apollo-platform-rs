//! Guard refusals, which exit with their own code

use miette::Diagnostic;
use std::fmt;
use thiserror::Error;

/// A guard refused the action because it would be unsafe in the current state.
///
/// Commands exit 2 on a refusal and 1 on any other error, so a caller can
/// tell the two apart. `code` names the guard, such as `policy_drift`.
#[derive(Debug, Error)]
#[error("{message}")]
pub(crate) struct Refusal {
    code: &'static str,
    message: String,
    help: String,
}

impl Refusal {
    /// `help` says how to get past the guard.
    pub(crate) fn new(
        code: &'static str,
        message: impl Into<String>,
        help: impl Into<String>,
    ) -> Self {
        Self {
            code,
            message: message.into(),
            help: help.into(),
        }
    }

    #[cfg(test)]
    pub(crate) fn code(&self) -> &'static str {
        self.code
    }

    /// The process exit code for a failed command: 2 for a refusal, 1 otherwise.
    pub(crate) fn exit_code(error: &miette::Report) -> i32 {
        if error.downcast_ref::<Self>().is_some() {
            2
        } else {
            1
        }
    }
}

impl Diagnostic for Refusal {
    fn code<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        Some(Box::new(self.code))
    }

    fn help<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        Some(Box::new(&self.help))
    }
}

#[cfg(test)]
mod tests {
    use super::Refusal;

    #[test]
    fn a_refusal_exits_2_and_any_other_error_exits_1() {
        let refusal = Refusal::new("prep_not_merged", "Prep PR #3 is open", "Merge it first");
        assert_eq!(Refusal::exit_code(&refusal.into()), 2);
        assert_eq!(Refusal::exit_code(&miette::miette!("boom")), 1);
    }
}
