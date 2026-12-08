//! How this crate makes its errors: a static template, its values as named details, and
//! the text filled in from them. The tool runs off the frame, so its messages are built.

use std::path::Path;

use t3dd_base::{BuiltDetail, EngineError, ErrorCode, ErrorMessage, MessageTemplate};

use crate::codes;

/// The error `code`, its text made from `template` and `details`.
pub(crate) fn fail(
    code: ErrorCode,
    template: &'static MessageTemplate,
    details: Vec<(&'static str, BuiltDetail)>,
) -> EngineError {
    let text = fill(template.text, &details);
    EngineError::built(code, template, text, details)
}

/// The word of `all` whose text (`as_str`) is `written`; when none is, the error `code`, from
/// `template`, whose one mark, `field`, names the word written, quoted. The one reading of a
/// word among those of a type of the tool.
pub(crate) fn word_among<T: Copy>(
    all: &[T],
    as_str: fn(T) -> &'static str,
    written: &str,
    (code, template, field): (ErrorCode, &'static MessageTemplate, &'static str),
) -> Result<T, EngineError> {
    all.iter()
        .copied()
        .find(|word| as_str(*word) == written)
        .ok_or_else(|| {
            fail(
                code,
                template,
                vec![(field, text(format!("\"{written}\"")))],
            )
        })
}

/// What opens a mark of a template, `{name}`.
const MARK_OPEN: char = '{';

/// What closes a mark of a template.
const MARK_CLOSE: char = '}';

/// `text` with each mark `{name}` replaced by the detail of that name; a mark without a
/// detail stays as it is.
fn fill(text: &str, details: &[(&'static str, BuiltDetail)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find(MARK_OPEN) {
        out.push_str(&rest[..open]);
        let after = &rest[open + MARK_OPEN.len_utf8()..];
        let Some(close) = after.find(MARK_CLOSE) else {
            out.push_str(&rest[open..]);
            return out;
        };
        let name = &after[..close];
        let after_mark = close + MARK_CLOSE.len_utf8();
        match details.iter().find(|(key, _)| *key == name) {
            Some((_, detail)) => out.push_str(&detail.to_string()),
            None => out.push_str(&rest[open..open + MARK_OPEN.len_utf8() + after_mark]),
        }
        rest = &after[after_mark..];
    }
    out.push_str(rest);
    out
}

/// A text detail.
pub(crate) fn text(value: impl Into<String>) -> BuiltDetail {
    BuiltDetail::Text(value.into())
}

/// A detail made of several texts.
pub(crate) fn texts<S: AsRef<str>>(values: &[S]) -> BuiltDetail {
    BuiltDetail::Texts(
        values
            .iter()
            .map(|value| value.as_ref().to_owned())
            .collect(),
    )
}

/// A path, as a text detail.
pub(crate) fn path(value: &Path) -> BuiltDetail {
    BuiltDetail::Text(value.display().to_string())
}

static IO_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "cannot {action} {path}: {reason}",
    &["action", "path", "reason"],
    None,
    None,
);

/// A file of the project could not be read or written.
pub(crate) fn io_failed(action: &'static str, at: &Path, error: &std::io::Error) -> EngineError {
    fail(
        codes::IO_FAILED,
        &IO_TEMPLATE,
        vec![
            ("action", text(action)),
            ("path", path(at)),
            ("reason", text(error.to_string())),
        ],
    )
}

/// What reading the file `at` gave: none when it is missing, any other failure an error.
fn optional<T>(read: std::io::Result<T>, at: &Path) -> Result<Option<T>, EngineError> {
    match read {
        Ok(found) => Ok(Some(found)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_failed("read", at, &error)),
    }
}

/// `error`, with the detail `name` joined to it: what went wrong after it, which does not
/// change what the caller is told first. A message still encoded is made into text first,
/// so that the detail is never lost.
pub(crate) fn with_detail(
    mut error: EngineError,
    name: &'static str,
    detail: BuiltDetail,
) -> EngineError {
    if let ErrorMessage::Encoded { template, .. } = &error.message {
        error.message = ErrorMessage::built(template, error.message.to_string(), Vec::new());
    }
    if let ErrorMessage::Built(built) = &mut error.message {
        built.details.push((name, detail));
    }
    error
}

/// The bytes of the file `at`; none when it is missing.
pub(crate) fn read_optional_bytes(at: &Path) -> Result<Option<Vec<u8>>, EngineError> {
    optional(std::fs::read(at), at)
}

/// The text of the file `at`; none when it is missing. A file that is not UTF-8 is an
/// error.
pub(crate) fn read_optional_text(at: &Path) -> Result<Option<String>, EngineError> {
    optional(std::fs::read_to_string(at), at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_filled_from_details() {
        static TEMPLATE: MessageTemplate =
            MessageTemplate::checked("{a} needs {b}", &["a", "b"], None, None);
        let error = fail(
            codes::MODULE_REQUIRED,
            &TEMPLATE,
            vec![("a", text("sky")), ("b", texts(&["renderer", "gpu"]))],
        );
        assert_eq!(
            error.to_string(),
            "project.module_required: sky needs renderer, gpu"
        );
        assert_eq!(fill("{missing} and {", &[]), "{missing} and {");
    }

    #[test]
    fn a_joined_detail_is_kept_on_an_encoded_message() {
        let encoded = EngineError::new(
            codes::IO_FAILED,
            t3dd_base::message!("cannot write {at}", at = "Cargo.lock"),
        );
        let joined = with_detail(encoded, "lock_not_given_back", text("the disk is full"));
        assert_eq!(
            joined.to_string(),
            "project.io_failed: cannot write Cargo.lock"
        );
        let kept = match &joined.message {
            ErrorMessage::Built(built) => built.details.iter().any(|(name, detail)| {
                *name == "lock_not_given_back" && detail.to_string() == "the disk is full"
            }),
            ErrorMessage::Encoded { .. } => false,
        };
        assert!(kept);
    }
}
