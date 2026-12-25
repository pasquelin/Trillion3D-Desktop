//! A notification written as Windows reads it: its text, and the identity of the program.

use crate::notification::NotificationRequest;

/// Fixed (format): what the system gives back when a person presses the button of a notification.
pub(crate) const BUTTON: &str = "t3dd.action";
/// Fixed (format): what it gives back for a press on the body.
const BODY: &str = "t3dd.body";
/// Fixed (format): the start of the identity of a program that chooses none.
const OWN_IDENTITY: &str = "Trillion3D.";
/// Fixed (format): the folder of the registry of the person where Windows looks for the programs that
/// notify.
const REGISTERED: &str = r"Software\Classes\AppUserModelId";

/// `words` as the text of an element or of an attribute; the characters the format forbids left out.
fn written(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    for one in words.chars() {
        match one {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' | '\r' | '\t' => out.push(one),
            '\u{FFFE}' | '\u{FFFF}' => {}
            _ if one < ' ' => {}
            _ => out.push(one),
        }
    }
    out
}

/// `notification` as Windows reads it, in silence or with the sound of the system.
pub(crate) fn toast(notification: &NotificationRequest, sound: bool) -> String {
    let title = written(&notification.title);
    let body = written(&notification.body);
    let actions = notification
        .action
        .as_deref()
        .map_or_else(String::new, |words| {
            format!(
                "<actions><action content=\"{}\" arguments=\"{BUTTON}\"/></actions>",
                written(words)
            )
        });
    format!(
        "<toast launch=\"{BODY}\"><visual><binding template=\"ToastGeneric\"><text>{title}</text>\
         <text>{body}</text></binding></visual>{actions}<audio silent=\"{}\"/></toast>",
        !sound
    )
}

/// The identity `chosen` in the settings; with none, one made of the name of the file of the program.
/// None when it holds a character that has another meaning in the registry.
pub(crate) fn identity(chosen: &str, program: &str) -> Option<String> {
    let plain = |one: char| one.is_ascii_alphanumeric() || matches!(one, '.' | '-' | '_');
    if chosen.is_empty() {
        let own: String = program.chars().filter(|&one| plain(one)).collect();
        return Some(format!("{OWN_IDENTITY}{own}"));
    }
    chosen.chars().all(plain).then(|| chosen.to_owned())
}

/// Where the program of `identity` is registered, under the registry of the person.
pub(crate) fn registered_at(identity: &str) -> String {
    format!("{REGISTERED}\\{identity}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words of a person are words, never a part of the format: a name of a file may hold any.
    #[test]
    fn the_words_of_a_notification_are_never_read_as_its_format() {
        let notification = NotificationRequest {
            title: "<b>A & \"B\"</b>\u{1}".to_owned(),
            action: Some("\"/><x".to_owned()),
            ..NotificationRequest::default()
        };
        let made = toast(&notification, true);
        assert!(
            made.contains("<text>&lt;b&gt;A &amp; &quot;B&quot;&lt;/b&gt;</text>"),
            "{made}"
        );
        assert!(
            made.contains("content=\"&quot;/&gt;&lt;x\" arguments=\"t3dd.action\""),
            "{made}"
        );
    }

    #[test]
    fn a_notification_has_a_button_and_a_sound_only_when_asked() {
        let plain = toast(&NotificationRequest::default(), false);
        assert!(
            !plain.contains("<actions>") && plain.contains("silent=\"true\""),
            "{plain}"
        );
        assert!(toast(&NotificationRequest::default(), true).contains("silent=\"false\""));
    }

    /// A separator would register the program elsewhere in the registry.
    #[test]
    fn an_identity_never_leaves_its_place_in_the_registry() {
        assert_eq!(
            identity("", "my game").as_deref(),
            Some("Trillion3D.mygame")
        );
        assert_eq!(
            identity("dev.studio.game", "x").as_deref(),
            Some("dev.studio.game")
        );
        for chosen in [r"a\b", "a/b", "a b", "é"] {
            assert_eq!(identity(chosen, "x"), None, "{chosen}");
        }
        assert_eq!(registered_at("a.b"), r"Software\Classes\AppUserModelId\a.b");
    }
}
