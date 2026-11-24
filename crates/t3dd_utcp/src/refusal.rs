//! The refusals of this crate: an error of a command with a stable code of the registry, a
//! message made off the frame from a template of one value, and its hint.

use t3dd_base::{BuiltDetail, MessageTemplate};
use t3dd_command::CommandError;

/// The error of `code` whose message is `template`, its one mark `{name}` replaced by `value`.
pub(crate) fn refusal(
    code: t3dd_base::ErrorCode,
    template: &'static MessageTemplate,
    name: &'static str,
    value: String,
) -> CommandError {
    let text = template.text.replace(&format!("{{{name}}}"), &value);
    CommandError::built(code, template, text, vec![(name, BuiltDetail::Text(value))])
}

#[cfg(test)]
mod tests {
    use t3dd_command::codes;

    use super::*;

    static ONE_VALUE: MessageTemplate = MessageTemplate::checked(
        "nothing at {place}",
        &["place"],
        Some("look at {place} again"),
        Some("command.list"),
    );

    #[test]
    fn refusal_writes_its_value_in_the_text_and_the_details() {
        let error = refusal(codes::NOT_FOUND, &ONE_VALUE, "place", "the end".to_owned());
        assert_eq!(error.code(), codes::NOT_FOUND);
        assert_eq!(error.to_string(), "command.not_found: nothing at the end");
        let mut hint = String::new();
        assert!(
            error
                .0
                .message
                .write_hint(&t3dd_base::NoNames, &mut hint)
                .is_ok()
        );
        assert_eq!(hint, "look at the end again");
    }
}
