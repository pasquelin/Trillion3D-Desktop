//! The error of a command is the engine's error, wrapped (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.3 of
//! docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md): the same size, under the threshold of the lint on large
//! errors, and an encoded message allocates nothing, so an error may arise at the boundary
//! of a frame. A built message (a text made off the frame) is for the gate, and for the end of a
//! call held made on a worker in a lot that opens no step (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.5.3): never in
//! a step nor on the thread that conducts the frame.

use core::fmt;

use t3dd_base::{BuiltDetail, EngineError, ErrorCode, ErrorMessage, FieldPath, MessageTemplate};

/// The error a command answers with: an `EngineError`, nothing more.
#[derive(Clone, PartialEq, Debug)]
pub struct CommandError(pub EngineError);

impl From<EngineError> for CommandError {
    fn from(error: EngineError) -> Self {
        Self(error)
    }
}

impl CommandError {
    /// An error of `code` with an encoded message (made by `t3dd_base::message!`).
    pub fn new(code: ErrorCode, message: ErrorMessage) -> Self {
        Self(EngineError::new(code, message))
    }

    /// An error whose text is made off the frame, with its details.
    pub fn built(
        code: ErrorCode,
        template: &'static MessageTemplate,
        text: String,
        details: Vec<(&'static str, BuiltDetail)>,
    ) -> Self {
        Self(EngineError::built(code, template, text, details))
    }

    /// The stable code.
    pub fn code(&self) -> ErrorCode {
        self.0.code
    }

    /// The same error, about `field`.
    #[must_use]
    pub fn at_field(self, field: FieldPath) -> Self {
        Self(self.0.at_field(field))
    }

    /// The same error, worth retrying.
    #[must_use]
    pub fn worth_retrying(self) -> Self {
        Self(self.0.worth_retrying())
    }
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for CommandError {}

/// Why a set of commands could not enter the registry: a name, a domain, a declaration.
/// Raised before the first frame, so its message may be built.
#[derive(Clone, PartialEq, Debug)]
pub struct RegistrationError(pub EngineError);

impl RegistrationError {
    /// The stable code.
    pub fn code(&self) -> ErrorCode {
        self.0.code
    }
}

impl fmt::Display for RegistrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for RegistrationError {}

/// The template of the errors whose text the registry builds itself.
pub(crate) static BUILT: MessageTemplate =
    MessageTemplate::checked("{what}", &["what"], None, None);

/// An error with a built text and no detail, off the frame.
pub(crate) fn built(code: ErrorCode, text: String) -> CommandError {
    CommandError::built(code, &BUILT, text, Vec::new())
}

/// A registration error with a built text, before the first frame.
pub(crate) fn refused(code: ErrorCode, text: String) -> RegistrationError {
    RegistrationError(EngineError::built(code, &BUILT, text, Vec::new()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codes;

    #[test]
    fn a_command_error_is_the_engine_error() {
        assert_eq!(size_of::<CommandError>(), size_of::<EngineError>());
        assert!(size_of::<CommandError>() <= 120);
        let error = CommandError::new(
            codes::BUSY,
            t3dd_base::message!(
                "input queue full; retry in {retry_after_ms} ms",
                retry_after_ms = 8_u32
            ),
        );
        assert_eq!(error.code(), codes::BUSY);
        assert!(error.to_string().starts_with("command.busy"));
    }
}
