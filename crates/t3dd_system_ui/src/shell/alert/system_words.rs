//! An alert in a box whose buttons have the words of the system: which button of the request each one
//! is, and the text that says so.

use crate::alert::{AlertRequest, AlertRole};

/// Fixed (structure): the lines of a message such a box shows at most. It neither scrolls nor stops at the
/// edge of the screen: a longer one would push its last words and its buttons out.
const MESSAGE_LINES_MOST: usize = 20;
/// Fixed (structure): the signs of that message at most, for the same reason: long lines fold.
const MESSAGE_SIGNS_MOST: usize = 1200;

/// The start of `message` that fits such a box, which says when words are left out.
fn fitting(message: &str) -> String {
    let message = message.trim_end();
    let line = message.match_indices('\n').nth(MESSAGE_LINES_MOST - 1);
    let sign = message.char_indices().nth(MESSAGE_SIGNS_MOST);
    let most = message.len();
    let end = line
        .map_or(most, |(at, _)| at)
        .min(sign.map_or(most, |(at, _)| at));
    let left_out = if end < most { "\u{2026}" } else { "" };
    format!("{}{left_out}", &message[..end])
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

/// `asked` as a box of the system shows it.
pub(crate) fn laid(asked: &AlertRequest) -> Laid {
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
        text.push_str(&fitting(&asked.message));
    }
    if asked.buttons.len() > 1 {
        text.push('\n');
        for (number, (_, button)) in (1..).zip(shown()) {
            text.push_str(&format!("\n{number}. {}", button.words));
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

    /// The words of the buttons stay on the screen, however long the message is.
    #[test]
    fn a_long_message_is_cut_before_it_pushes_the_buttons_out() {
        let mut long = alert(&[("Go", AlertRole::Action), ("Stay", AlertRole::Cancel)]);
        long.message = "one\n".repeat(100);
        let text = laid(&long).text;
        assert!(text.ends_with("one\u{2026}\n\n1. Go\n2. Stay"), "{text}");
        assert_eq!(text.matches("one").count(), MESSAGE_LINES_MOST);
        assert_eq!(
            fitting(&"é".repeat(5000)).chars().count(),
            MESSAGE_SIGNS_MOST + 1
        );
        assert_eq!(
            fitting(&"one\n".repeat(MESSAGE_LINES_MOST))
                .matches('\u{2026}')
                .count(),
            0
        );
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
