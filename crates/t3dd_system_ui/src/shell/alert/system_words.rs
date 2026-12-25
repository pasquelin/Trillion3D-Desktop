//! An alert in a box whose buttons have the words of the system: which button of the request each one
//! is, and the text that says so.

use crate::alert::{AlertRequest, AlertRole};
use crate::settings::OsDialogSettings;

/// The start of `words` within `lines` lines and `signs` signs, which says when words are left out. Such a
/// box neither scrolls nor stops at the edge of the screen: longer words would push its buttons out.
fn fitting(words: &str, lines: u32, signs: u32) -> String {
    let words = words.trim_end();
    let sized = |count: u32| usize::try_from(count).unwrap_or(usize::MAX);
    let line = words
        .match_indices('\n')
        .nth(sized(lines).saturating_sub(1));
    let sign = words.char_indices().nth(sized(signs));
    let most = words.len();
    let end = line
        .map_or(most, |(at, _)| at)
        .min(sign.map_or(most, |(at, _)| at));
    let left_out = if end < most { "\u{2026}" } else { "" };
    format!("{}{left_out}", &words[..end])
}

/// An alert as such a box shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Laid {
    /// The buttons of the request, in the order of those of the system: the one that gives up last, as
    /// the system puts Cancel. One alone is OK, two are OK and Cancel, three are Yes, No and Cancel.
    pub(crate) places: Vec<u32>,
    /// The place among them of the one Enter presses.
    pub(crate) enter: usize,
    /// The question, the rest, then what each button does, numbered in their order: the words of the
    /// system alone do not say what is lost.
    pub(crate) text: String,
}

/// `asked` as a box of the system shows it, its words cut as `settings` say.
pub(crate) fn laid(asked: &AlertRequest, settings: &OsDialogSettings) -> Laid {
    let (last, first): (Vec<_>, Vec<_>) = (0u32..)
        .zip(&asked.buttons)
        .partition(|(_, button)| button.role == AlertRole::Cancel);
    let shown = || first.iter().chain(&last);
    let places = if asked.buttons.is_empty() {
        vec![0]
    } else {
        shown().map(|&(place, _)| place).collect::<Vec<u32>>()
    };
    let enter = places
        .iter()
        .position(|&place| place == asked.enter_button())
        .unwrap_or_default();
    let mut text = asked.title.clone();
    if !asked.message.is_empty() {
        text.push_str("\n\n");
        text.push_str(&asked.message);
    }
    let mut text = fitting(&text, settings.text_lines_most, settings.text_signs_most);
    if asked.buttons.len() > 1 {
        text.push('\n');
        for (number, (_, button)) in (1..).zip(shown()) {
            let words = fitting(&button.words, 1, settings.button_signs_most);
            text.push_str(&format!("\n{number}. {words}"));
        }
    }
    // The system ends a text at its first zero.
    text.retain(|one| one != '\0');
    Laid {
        places,
        enter,
        text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alert::tests::button;

    /// `asked` under the settings by default.
    fn laid(asked: &AlertRequest) -> Laid {
        super::laid(asked, &OsDialogSettings::default())
    }

    fn alert(buttons: &[(&str, AlertRole)]) -> AlertRequest {
        AlertRequest {
            title: "Save the level?".to_owned(),
            buttons: buttons
                .iter()
                .map(|&(words, role)| button(words, role))
                .collect(),
            ..AlertRequest::default()
        }
    }

    /// The button pressed is the one of the request, wherever the request puts the one that gives up.
    #[test]
    fn the_button_that_gives_up_is_the_cancel_of_the_system() {
        use AlertRole::{Action, Cancel, Destructive};
        let made = laid(&alert(&[
            ("Cancel", Cancel),
            ("Save", Action),
            ("Do not save", Destructive),
        ]));
        assert_eq!(made.places, [1, 2, 0]);
        assert_eq!(
            made.text,
            "Save the level?\n\n1. Save\n2. Do not save\n3. Cancel"
        );
        assert_eq!(
            laid(&alert(&[("Go", Action), ("Stay", Cancel)])).places,
            [0, 1]
        );
    }

    /// Enter never presses what loses work, whatever the order.
    #[test]
    fn enter_presses_the_button_the_request_says() {
        use AlertRole::{Action, Cancel, Destructive};
        let loses = laid(&alert(&[("Delete", Destructive), ("Cancel", Cancel)]));
        assert_eq!((loses.places, loses.enter), (vec![0, 1], 1));
        let acts = laid(&alert(&[("Cancel", Cancel), ("Go", Action)]));
        assert_eq!(
            (acts.places, acts.enter),
            (vec![1, 0], 1),
            "the first of the request"
        );
        let mut marked = alert(&[("Cancel", Cancel), ("Go", Action)]);
        if let Some(go) = marked.buttons.last_mut() {
            go.enter = true;
        }
        assert_eq!(laid(&marked).enter, 0);
    }

    /// The buttons stay on the screen, however long the title, the message or their own words are.
    #[test]
    fn long_words_are_cut_before_they_push_the_buttons_out() {
        let settings = OsDialogSettings {
            text_lines_most: 5,
            text_signs_most: 40,
            button_signs_most: 6,
            ..OsDialogSettings::default()
        };
        let mut long = alert(&[("Go", AlertRole::Action), ("Stay", AlertRole::Cancel)]);
        let text = |asked: &AlertRequest| super::laid(asked, &settings).text;
        long.message = "one\n".repeat(100);
        assert_eq!(
            text(&long),
            "Save the level?\n\none\none\none\u{2026}\n\n1. Go\n2. Stay"
        );
        long.message = "one\n".repeat(3);
        assert!(!text(&long).contains('\u{2026}'), "all of it fits");
        long.title = "é".repeat(5000);
        assert_eq!(
            text(&long),
            format!("{}\u{2026}\n\n1. Go\n2. Stay", "é".repeat(40))
        );
        for words in ["Goes far away", "Goes f\nar"] {
            let long = alert(&[(words, AlertRole::Action), ("Stay", AlertRole::Cancel)]);
            assert_eq!(text(&long), "Save the level?\n\n1. Goes f\u{2026}\n2. Stay");
        }
    }

    /// One button says nothing more than the question; the message comes between.
    #[test]
    fn an_alert_of_one_button_shows_its_words_alone() {
        let mut told = alert(&[]);
        told.message = "42 files\0 are missing".to_owned();
        let made = laid(&told);
        assert_eq!((made.places, made.enter), (vec![0], 0));
        assert_eq!(made.text, "Save the level?\n\n42 files are missing");
        assert_eq!(
            laid(&alert(&[("Fine", AlertRole::Action)])).text,
            "Save the level?"
        );
    }
}
