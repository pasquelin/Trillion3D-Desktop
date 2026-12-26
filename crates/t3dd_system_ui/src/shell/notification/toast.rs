//! A notification written as Windows reads it, and where Windows looks for the program.

use super::markup::replaced;
use super::names::{BODY, BUTTON};
use crate::notification::NotificationRequest;
use crate::shell::cut::cut;

/// Fixed (format): the folder of the registry of the person where Windows looks for the programs that
/// notify.
const REGISTERED: &str = r"Software\Classes\AppUserModelId";

/// Fixed (standard): the most bytes of the title once written. Windows imposes 5 KiB for a whole
/// notification, its format included; how the title, the body and the button share them (1000, 3000,
/// 500) is our choice. Not a setting: another share shows no more, for Windows shows a few lines, and one
/// too large has the notification refused.
const TITLE_BYTES_MOST: usize = 1000;
/// Fixed (standard): the most bytes of the body once written, for the same reason.
const BODY_BYTES_MOST: usize = 3000;
/// Fixed (standard): the most bytes of the words of the button once written, for the same reason.
const ACTION_BYTES_MOST: usize = 500;

/// `words` as the text of an element or of an attribute, the end past `most` bytes left out, which it then
/// says.
fn written(words: &str, most: usize) -> String {
    let room = |sign: &str| -> usize {
        sign.chars()
            .map(|one| replaced(one).map_or(one.len_utf8(), str::len))
            .sum()
    };
    let (kept, mark) = cut(words, most, room);
    let mut out = String::with_capacity(most.min(words.len()));
    for one in kept.chars() {
        match replaced(one) {
            Some(written) => out.push_str(written),
            None => out.push(one),
        }
    }
    out.push_str(mark);
    out
}

/// `notification` as Windows reads it, in silence or with the sound of the system.
pub(crate) fn toast(notification: &NotificationRequest, sound: bool) -> String {
    let title = written(&notification.title, TITLE_BYTES_MOST);
    let body = written(&notification.body, BODY_BYTES_MOST);
    let actions = notification
        .action
        .as_deref()
        .map_or_else(String::new, |words| {
            format!(
                "<actions><action content=\"{}\" arguments=\"{BUTTON}\"/></actions>",
                written(words, ACTION_BYTES_MOST)
            )
        });
    format!(
        "<toast launch=\"{BODY}\"><visual><binding template=\"ToastGeneric\"><text>{title}</text>\
         <text>{body}</text></binding></visual>{actions}<audio silent=\"{}\"/></toast>",
        !sound
    )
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

    /// Windows refuses a notification written in more bytes, signs replaced included.
    #[test]
    fn a_long_notification_is_cut_below_what_windows_takes() {
        const WINDOWS_TAKES: usize = 5 * 1024;
        let long = "&\"é".repeat(3000);
        let made = toast(
            &NotificationRequest {
                title: long.clone(),
                body: long.clone(),
                action: Some(long),
                ..NotificationRequest::default()
            },
            true,
        );
        assert!(made.len() < WINDOWS_TAKES, "{}", made.len());
        assert_eq!(made.matches('\u{2026}').count(), 3, "{made}");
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

    #[test]
    fn a_program_is_registered_under_its_identity() {
        assert_eq!(registered_at("a.b"), r"Software\Classes\AppUserModelId\a.b");
    }
}
