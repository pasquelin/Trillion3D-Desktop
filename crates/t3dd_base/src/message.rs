//! The error of the engine: a code, a message (a static template and encoded values, or,
//! off the frame, a text already made), the path of the field it is about, and whether to
//! retry. The hint, the command to call and the details of the envelope are drawn from
//! the message.

use core::fmt;

use crate::args::{
    ArgsView, MESSAGE_ARGS_SLOTS, MessageArgs, NameLookup, NoNames, OPENING_BRACE_TWICE,
    write_formatted, write_marks,
};
use crate::error::ErrorCode;
use crate::field_path::FieldPath;
use crate::label::same_text;

/// Fixed (format): what stands between a name or a code and its text, `domain.reason: text`: an
/// error said as text, a line of the journal under a code, a line that names a setting and says
/// what it lacks.
pub const CODE_SEPARATOR: &str = ": ";

/// Writes the head of an error said as text: its code, then [`CODE_SEPARATOR`]
/// (`domain.reason: `). The one writing of it, that the text of each error of the engine begins
/// with, its own words after.
///
/// # Errors
///
/// What the formatter refuses.
#[inline]
pub fn write_code_head(f: &mut fmt::Formatter<'_>, code: ErrorCode) -> fmt::Result {
    f.write_str(code.as_str())?;
    f.write_str(CODE_SEPARATOR)
}

/// The template of a message: a `static`, made by `message!`. Its text names each value by
/// a mark `{name}`; the names are its keys in the details of the envelope. Its hint may use
/// the same marks. The names and the marks are checked against each other at compile time.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MessageTemplate {
    /// The text, with a mark `{name}` per value; `{{` and `}}` write a brace.
    pub text: &'static str,
    /// The names of the values, in the order they are encoded.
    pub names: &'static [&'static str],
    /// A sentence of help, which may use the same marks.
    pub hint: Option<&'static str>,
    /// The command to call, structured, so that an agent calls it without reading text.
    pub hint_command: Option<&'static str>,
}

/// Whether `names` holds a name twice.
const fn has_duplicate(names: &[&str]) -> bool {
    let mut first = 0;
    while first < names.len() {
        let name = names[first].as_bytes();
        let mut other = first + 1;
        while other < names.len() {
            if same_text(names[other].as_bytes(), name) {
                return true;
            }
            other += 1;
        }
        first += 1;
    }
    false
}

/// Whether every mark of `text` names one of `names` (a bare `{}` or an unclosed mark is
/// refused), and, when `every_name_used`, every name has a mark. More than
/// `MESSAGE_ARGS_SLOTS` names never match: their mask stays narrow.
const fn marks_match(text: &str, names: &[&str], every_name_used: bool) -> bool {
    if names.len() > MESSAGE_ARGS_SLOTS {
        return false;
    }
    let bytes = text.as_bytes();
    let mut used: u64 = 0;
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'{' {
            at += 1;
            continue;
        }
        if at + 1 < bytes.len() && bytes[at + 1] == b'{' {
            at += OPENING_BRACE_TWICE.len();
            continue;
        }
        let start = at + 1;
        let mut end = start;
        while end < bytes.len() && bytes[end] != b'}' {
            end += 1;
        }
        if end == bytes.len() || end == start {
            return false;
        }
        let (_, from_start) = bytes.split_at(start);
        let (mark, _) = from_start.split_at(end - start);
        let mut found = false;
        let mut name = 0;
        while name < names.len() {
            if same_text(mark, names[name].as_bytes()) {
                found = true;
                used |= 1 << name;
            }
            name += 1;
        }
        if !found {
            return false;
        }
        at = end + 1;
    }
    !every_name_used || used == (1 << names.len()) - 1
}

impl MessageTemplate {
    /// A template, checked: at most `MESSAGE_ARGS_SLOTS` names, none twice; each mark of
    /// the text and of the hint names a value, and each value has a mark in the text. Made
    /// by `message!` in a `static`, so that a mismatch is a compile error.
    ///
    /// The check bounds the names, not the slots: an identifier of 128 bits takes two
    /// slots and a text one or more, so six names may still need more than six slots. A
    /// value past the room is dropped when written: its mark stays as it is in the text,
    /// and `ArgsView::dropped` reports the loss; it never shifts a later value under the
    /// wrong name.
    ///
    /// # Panics
    ///
    /// On a mismatch, a name given twice, or more names than a message has slots.
    pub const fn checked(
        text: &'static str,
        names: &'static [&'static str],
        hint: Option<&'static str>,
        hint_command: Option<&'static str>,
    ) -> Self {
        assert!(
            names.len() <= MESSAGE_ARGS_SLOTS,
            "a message names at most MESSAGE_ARGS_SLOTS values"
        );
        assert!(
            !has_duplicate(names),
            "a message names each of its values once"
        );
        assert!(
            marks_match(text, names, true),
            "each mark of a message names one of its values, and each value has its mark in the text"
        );
        if let Some(hint) = hint {
            assert!(
                marks_match(hint, names, false),
                "each mark of a hint names one of the values of its message"
            );
        }
        Self {
            text,
            names,
            hint,
            hint_command,
        }
    }
}

/// A detail of a message built off the frame.
#[derive(Clone, PartialEq, Debug)]
pub enum BuiltDetail {
    /// An unsigned integer.
    Unsigned(u64),
    /// A signed integer.
    Signed(i64),
    /// A real number.
    Float(f64),
    /// A boolean.
    Bool(bool),
    /// A text.
    Text(String),
    /// A list of texts (the near names of an unknown command).
    Texts(Vec<String>),
}

impl fmt::Display for BuiltDetail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsigned(value) => write!(f, "{value}"),
            Self::Signed(value) => write!(f, "{value}"),
            Self::Float(value) => write!(f, "{value}"),
            Self::Bool(value) => write!(f, "{value}"),
            Self::Text(text) => f.write_str(text),
            Self::Texts(texts) => {
                for (at, text) in texts.iter().enumerate() {
                    if at > 0 {
                        f.write_str(", ")?;
                    }
                    f.write_str(text)?;
                }
                Ok(())
            }
        }
    }
}

/// A message whose text is already made: an error of input or output and its path, the
/// output of a tool, or details that the gate of the commands computes. Off the frame
/// only. It keeps its template for the hint and the command to call.
#[derive(Clone, PartialEq, Debug)]
pub struct BuiltMessage {
    /// The template of the error, for its hint and its command to call.
    pub template: &'static MessageTemplate,
    /// The text.
    pub text: String,
    /// The details, by name.
    pub details: Vec<(&'static str, BuiltDetail)>,
}

/// The message of an error. Formatted when read, by the surface that renders the envelope.
#[derive(Clone, PartialEq, Debug)]
pub enum ErrorMessage {
    /// A static template and its values: no allocation, so it may arise anywhere, the frame
    /// included.
    Encoded {
        /// The template.
        template: &'static MessageTemplate,
        /// The values, in the order of the names of the template.
        args: MessageArgs,
    },
    /// A text already made: off the frame only.
    Built(Box<BuiltMessage>),
}

impl ErrorMessage {
    /// A message whose text is already made, off the frame.
    pub fn built(
        template: &'static MessageTemplate,
        text: String,
        details: Vec<(&'static str, BuiltDetail)>,
    ) -> Self {
        Self::Built(Box::new(BuiltMessage {
            template,
            text,
            details,
        }))
    }

    /// The template: its hint and its command to call are those of the error.
    pub fn template(&self) -> &'static MessageTemplate {
        match self {
            Self::Encoded { template, .. } => template,
            Self::Built(built) => built.template,
        }
    }

    /// The values of an encoded message, named by its template: the details of the
    /// envelope. `None` for a built message, whose details are its own.
    pub fn args(&self) -> Option<ArgsView<'_>> {
        match self {
            Self::Encoded { args, .. } => Some(args.view()),
            Self::Built(_) => None,
        }
    }

    /// Writes the text, its values formatted.
    pub fn write_text(&self, lookup: &dyn NameLookup, out: &mut dyn fmt::Write) -> fmt::Result {
        match self {
            Self::Encoded { template, args } => {
                write_formatted(template.text, template.names, args.view(), lookup, out)
            }
            Self::Built(built) => out.write_str(&built.text),
        }
    }

    /// Writes the hint, with the same values: those of an encoded message, the details of
    /// a built one, by name; nothing when the template has none.
    pub fn write_hint(&self, lookup: &dyn NameLookup, out: &mut dyn fmt::Write) -> fmt::Result {
        let template = self.template();
        let Some(hint) = template.hint else {
            return Ok(());
        };
        match self {
            Self::Encoded { args, .. } => {
                write_formatted(hint, template.names, args.view(), lookup, out)
            }
            Self::Built(built) => write_marks(hint, out, &mut |name, out| match built
                .details
                .iter()
                .find(|(key, _)| *key == name)
            {
                Some((_, detail)) => write!(out, "{detail}").map(|()| true),
                None => Ok(false),
            }),
        }
    }
}

impl fmt::Display for ErrorMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_text(&NoNames, f)
    }
}

/// The error of the engine: four fields, at most 120 bytes, under the threshold of the
/// lint on large errors. Its envelope draws the rest from the message: `hint` and
/// `hint_command` from its template, `details` from its named values.
#[derive(Clone, PartialEq, Debug)]
pub struct EngineError {
    /// The stable code.
    pub code: ErrorCode,
    /// The message.
    pub message: ErrorMessage,
    /// The field the error is about; empty when it is about no field.
    pub field: FieldPath,
    /// Whether calling again may succeed.
    pub retryable: bool,
}

impl EngineError {
    /// An error about no field, not to retry.
    pub fn new(code: ErrorCode, message: ErrorMessage) -> Self {
        Self {
            code,
            message,
            field: FieldPath::EMPTY,
            retryable: false,
        }
    }

    /// An error of `code` whose text is made off the frame, with the hint of `template` and
    /// `details`: the one construction of such an error, for every crate.
    pub fn built(
        code: ErrorCode,
        template: &'static MessageTemplate,
        text: String,
        details: Vec<(&'static str, BuiltDetail)>,
    ) -> Self {
        Self::new(code, ErrorMessage::built(template, text, details))
    }

    /// The same error, about `field`.
    #[must_use]
    pub fn at_field(mut self, field: FieldPath) -> Self {
        self.field = field;
        self
    }

    /// The same error, marked worth retrying.
    #[must_use]
    pub fn worth_retrying(mut self) -> Self {
        self.retryable = true;
        self
    }
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_code_head(f, self.code)?;
        self.message.write_text(&NoNames, f)?;
        if !self.field.is_empty() {
            write!(f, " (field {})", self.field)?;
        }
        Ok(())
    }
}

impl std::error::Error for EngineError {}

/// Makes an `ErrorMessage::Encoded`: a checked static template and its values, encoded
/// without allocation. Each value is named, and the text marks it `{name}`; a hint and a
/// command to call may follow. The text, the hint and the command are constant `&'static str`:
/// written whole, or joined from constants (`joined_text!`, to cite a declared name by its
/// constant); the hint is checked at compile time either way.
///
/// ```
/// use t3dd_base::{EngineError, error_code, message};
/// error_code!(BUSY = "command.busy");
/// let error = EngineError::new(
///     BUSY,
///     message!("input queue full; retry in {retry_after_ms} ms", retry_after_ms = 20_u32;
///              hint = "wait {retry_after_ms} ms"; hint_command = "command.queue.status"),
/// )
/// .worth_retrying();
/// assert_eq!(error.to_string(), "command.busy: input queue full; retry in 20 ms");
/// assert_eq!(error.message.template().hint_command, Some("command.queue.status"));
/// ```
///
/// A name the text does not mark is refused at compile time:
///
/// ```compile_fail
/// let _ = t3dd_base::message!("input queue full", retry_after_ms = 20_u32);
/// ```
///
/// So is a mark that names no value:
///
/// ```compile_fail
/// let _ = t3dd_base::message!("retry in {retry_after_ms} ms");
/// ```
///
/// So is a mark of a hint joined from constants that names no value:
///
/// ```compile_fail
/// const NAME: &str = "window.max";
/// let _ = t3dd_base::message!("full"; hint = t3dd_base::joined_text!("raise ", NAME, " to {more}"));
/// ```
///
/// And a hint that is not a constant:
///
/// ```compile_fail
/// let hint = String::from("raise window.max");
/// let _ = t3dd_base::message!("full"; hint = hint.as_str());
/// ```
///
/// So is a name given twice:
///
/// ```compile_fail
/// let _ = t3dd_base::message!("{a}", a = 1_u8, a = 2_u8);
/// ```
///
/// So are more values than a message has slots (`MESSAGE_ARGS_SLOTS`):
///
/// ```compile_fail
/// let _ = t3dd_base::message!(
///     "{a}{b}{c}{d}{e}{f}{g}",
///     a = 1_u8, b = 2_u8, c = 3_u8, d = 4_u8, e = 5_u8, f = 6_u8, g = 7_u8
/// );
/// ```
#[macro_export]
macro_rules! message {
    ($text:expr $(, $name:ident = $value:expr)* $(; hint = $hint:expr)? $(; hint_command = $command:expr)?) => {{
        static TEMPLATE: $crate::MessageTemplate = $crate::MessageTemplate::checked(
            $text,
            &[$(::core::stringify!($name)),*],
            $crate::message_optional_text!($($hint)?),
            $crate::message_optional_text!($($command)?),
        );
        let mut args = $crate::MessageArgs::EMPTY;
        args.writer().write_all(&[$(&$value),*]);
        $crate::ErrorMessage::Encoded { template: &TEMPLATE, args }
    }};
}

/// For `message!`: an optional constant text, `None` when absent: written whole, or joined from
/// constants (`joined_text!`).
#[doc(hidden)]
#[macro_export]
macro_rules! message_optional_text {
    () => {
        ::core::option::Option::None
    };
    ($text:expr) => {
        ::core::option::Option::Some($text)
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::ArgValue;
    use crate::error::codes;
    use crate::test_support::Outcome;

    #[test]
    fn engine_error_fits_under_the_large_error_threshold() {
        assert!(
            size_of::<EngineError>() <= 120,
            "{} bytes",
            size_of::<EngineError>()
        );
        assert!(
            size_of::<ErrorMessage>() <= 64,
            "{} bytes",
            size_of::<ErrorMessage>()
        );
        assert!(
            size_of::<FieldPath>() <= 32,
            "{} bytes",
            size_of::<FieldPath>()
        );
    }

    #[test]
    fn a_hint_joined_from_constants_is_the_hint_written_whole() -> Outcome {
        const NAME: &str = "window.max";
        const COMMAND: &str = "window.list";
        let error = EngineError::new(
            codes::TEXT_INVALID,
            crate::message!("{count} windows", count = 3_u32;
                hint = crate::joined_text!("raise ", NAME, " past {count}"); hint_command = COMMAND),
        );
        let mut hint = String::new();
        error.message.write_hint(&NoNames, &mut hint)?;
        assert_eq!(hint, "raise window.max past 3");
        assert_eq!(error.message.template().hint_command, Some("window.list"));
        Ok(())
    }

    #[test]
    fn message_gives_text_hint_and_details() -> Outcome {
        let mut field = FieldPath::EMPTY;
        field.push(2)?;
        let error = EngineError::new(
            codes::TEXT_INVALID,
            crate::message!("unreadable {what} at byte {at}", what = "rate", at = 3_u32; hint = "write {what} as `120`"),
        )
        .at_field(field);
        assert_eq!(
            error.to_string(),
            "base.text_invalid: unreadable rate at byte 3 (field #2)"
        );
        let mut hint = String::new();
        error.message.write_hint(&NoNames, &mut hint)?;
        assert_eq!(hint, "write rate as `120`");
        let template = error.message.template();
        assert_eq!(template.names, ["what", "at"]);
        assert_eq!(template.hint_command, None);
        let details: Vec<(&str, ArgValue<'_>)> = template
            .names
            .iter()
            .copied()
            .zip(error.message.args().ok_or("an encoded message")?.values())
            .collect();
        assert_eq!(
            details,
            [
                (
                    "what",
                    ArgValue::Text {
                        text: "rate",
                        truncated: false
                    }
                ),
                ("at", ArgValue::Unsigned(3))
            ]
        );
        assert!(!error.retryable);

        let plain = crate::message!("nothing to say");
        assert_eq!(plain.to_string(), "nothing to say");
        let mut none = String::new();
        plain.write_hint(&NoNames, &mut none)?;
        assert!(none.is_empty());

        static IO_FAILED: MessageTemplate =
            MessageTemplate::checked("cannot read the file", &[], None, Some("project.validate"));
        let built = ErrorMessage::built(
            &IO_FAILED,
            String::from("cannot read settings/game.toml: permission denied"),
            vec![("near", BuiltDetail::Texts(vec![String::from("game.toml")]))],
        );
        assert_eq!(
            built.to_string(),
            "cannot read settings/game.toml: permission denied"
        );
        assert_eq!(built.template().hint_command, Some("project.validate"));
        assert!(built.args().is_none());
        Ok(())
    }

    #[test]
    fn template_marks_checked() {
        assert!(marks_match("retry in {ms} ms {{literal}}", &["ms"], true));
        assert!(!marks_match("retry in {ms} ms", &["ms", "count"], true));
        assert!(marks_match("retry in {ms} ms", &["ms", "count"], false));
        assert!(!marks_match("retry in {} ms", &["ms"], true));
        assert!(!marks_match("retry in {ms ms", &["ms"], true));
        assert!(!marks_match("retry in {other} ms", &["ms"], false));
        assert!(marks_match("no value", &[], true));
        // A name given twice, and more names than a message has slots.
        assert!(has_duplicate(&["ms", "s", "ms"]));
        assert!(!has_duplicate(&["ms", "s"]));
        assert!(marks_match(
            "{a}{b}{c}{d}{e}{f}",
            &["a", "b", "c", "d", "e", "f"],
            true
        ));
        assert!(!marks_match(
            "{a}{b}{c}{d}{e}{f}{g}",
            &["a", "b", "c", "d", "e", "f", "g"],
            true
        ));
    }

    #[test]
    fn built_message_fills_its_hint_from_its_details() -> Outcome {
        static UNKNOWN: MessageTemplate = MessageTemplate::checked(
            "unknown command {name}, near {near}",
            &["name", "near"],
            Some("did you mean {near}?"),
            None,
        );
        let built = ErrorMessage::built(
            &UNKNOWN,
            String::from("unknown command scnee.open"),
            vec![(
                "near",
                BuiltDetail::Texts(vec![
                    String::from("scene.open"),
                    String::from("scene.close"),
                ]),
            )],
        );
        let mut hint = String::new();
        built.write_hint(&NoNames, &mut hint)?;
        assert_eq!(hint, "did you mean scene.open, scene.close?");
        Ok(())
    }
}
