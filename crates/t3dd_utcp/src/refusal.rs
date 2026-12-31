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
    refusal_of(code, template, vec![(name, value)])
}

/// The error of `code` whose message is `template`, each mark `{name}` of its text replaced by
/// the value of that name in `values`, in one pass: a value that holds a mark is written as it
/// is, never read again. A mark with no value stays as it is. Each value is a detail too.
pub fn refusal_of(
    code: t3dd_base::ErrorCode,
    template: &'static MessageTemplate,
    values: Vec<(&'static str, String)>,
) -> CommandError {
    let mut text = String::with_capacity(template.text.len());
    let mut rest = template.text;
    while let Some(open) = rest.find('{') {
        let (before, mark) = rest.split_at(open);
        text.push_str(before);
        let filled = mark.find('}').and_then(|close| {
            let name = &mark[1..close];
            let value = values.iter().find(|(known, _)| *known == name)?;
            Some((close, value))
        });
        match filled {
            Some((close, (_, value))) => {
                text.push_str(value);
                rest = &mark[close + 1..];
            }
            None => {
                text.push('{');
                rest = &mark[1..];
            }
        }
    }
    text.push_str(rest);
    let details = values
        .into_iter()
        .map(|(name, value)| (name, BuiltDetail::Text(value)))
        .collect();
    CommandError::built(code, template, text, details)
}

#[cfg(test)]
mod tests {
    use t3dd_command::codes;

    use super::*;

    static ONE_VALUE: MessageTemplate = MessageTemplate::checked(
        "nothing at {place}",
        &["place"],
        Some("look at {place} again"),
        Some(t3dd_command::COMMAND_LIST),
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

    static TWO_VALUES: MessageTemplate =
        MessageTemplate::checked("{first} then {second}", &["first", "second"], None, None);

    /// A value that holds the mark of another is written as it is: the text is filled in one
    /// pass, never read again.
    #[test]
    fn a_value_that_holds_a_mark_is_never_filled_again() {
        let error = refusal_of(
            codes::NOT_FOUND,
            &TWO_VALUES,
            vec![
                ("first", "{second}".to_owned()),
                ("second", "two".to_owned()),
            ],
        );
        assert_eq!(error.to_string(), "command.not_found: {second} then two");
    }
}
