//! A name typed over where it is read (the row of a tree): opened on the whole name selected, so
//! that what is typed replaces it; validated by Enter, by a press elsewhere or by the focus lost,
//! its spaces at both ends left out, and given only when it is not empty and not the name it had;
//! Escape leaves the name as it was. The field is the one field of text.

use super::{Event, FieldKind, Intent, Look, Rect, TextField};
use crate::text::Text;

/// What a name typed over means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameIntent<'a> {
    /// Still typed over (a key, a caret, a selection).
    None,
    /// Closed on a new name: the caller gives it.
    Renamed(&'a str),
    /// Closed with the name as it was.
    Closed,
}

/// The state of a name typed over, made once by the caller.
#[derive(Clone, Debug)]
pub struct NameEdit {
    field: TextField,
    /// The name it had.
    from: String,
}

impl NameEdit {
    /// A name of `capacity` bytes at most. Off the images: it allocates its storage.
    pub fn new(capacity: usize) -> Self {
        Self {
            field: TextField::new(FieldKind::Text, "", capacity),
            from: String::with_capacity(capacity),
        }
    }

    /// Opens the name `name` to be typed over, all of it selected (another name still typed over
    /// is left as it was).
    pub fn open(&mut self, name: &str) {
        self.from.clear();
        self.from.push_str(name);
        self.field.start_selected();
        self.field.replace(name);
    }

    /// Gives up the name typed over: it is left as it was.
    pub fn give_up(&mut self) {
        self.field.give_up();
    }

    /// The field the name is typed in, to be drawn where the name was.
    pub fn field(&mut self) -> &mut TextField {
        &mut self.field
    }

    /// Takes `event` for the name typed over at `rect`.
    pub fn event(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        look: &Look,
        text: &Text,
    ) -> NameIntent<'_> {
        match self.field.event(event, rect, look, text) {
            Intent::Submitted => {
                let typed = self.field.text().trim();
                if typed.is_empty() || typed == self.from {
                    NameIntent::Closed
                } else {
                    NameIntent::Renamed(typed)
                }
            }
            Intent::Reverted => NameIntent::Closed,
            _ => NameIntent::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_kit::{NONE, text};
    use super::super::{Key, Look};
    use super::*;

    /// A name opened at `rect`, `typed` over it, then `last` given: what it meant.
    fn typed_then(name: &str, typed: &str, last: Event<'_>) -> Option<String> {
        let (look, text) = (
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                1.0,
            ),
            text(1.0),
        );
        let rect = Rect::new(0, 0, 200, look.control);
        let mut edit = NameEdit::new(48);
        edit.open(name);
        if !typed.is_empty() {
            assert_eq!(
                edit.event(Event::Text(typed), rect, &look, &text),
                NameIntent::None
            );
        }
        match edit.event(last, rect, &look, &text) {
            NameIntent::Renamed(words) => Some(words.to_owned()),
            NameIntent::Closed => None,
            NameIntent::None => Some("(still open)".to_owned()),
        }
    }

    #[test]
    fn a_name_typed_over_replaces_the_whole_name_and_is_given_once_validated() {
        let enter = Event::Key(Key::Enter, NONE);
        // Opened all selected: what is typed replaces it, its spaces at the ends left out.
        assert_eq!(
            typed_then("Box 3", "  Table ", enter),
            Some("Table".to_owned())
        );
        // A press elsewhere, the focus lost: kept too.
        let away = Event::Down((500.0, 5.0), NONE);
        assert_eq!(typed_then("Box 3", "Lamp", away), Some("Lamp".to_owned()));
        assert_eq!(
            typed_then("Box 3", "Lamp", Event::FocusLost),
            Some("Lamp".to_owned())
        );
        // Escape leaves it; nothing typed, the same name, or spaces alone change nothing.
        assert_eq!(
            typed_then("Box 3", "Lamp", Event::Key(Key::Escape, NONE)),
            None
        );
        assert_eq!(typed_then("Box 3", "", enter), None);
        assert_eq!(typed_then("Box 3", "Box 3", enter), None);
        assert_eq!(typed_then("Box 3", "   ", enter), None);
        // A press in it places the caret: still typed over.
        assert_eq!(
            typed_then("Box 3", "Lamp", Event::Down((20.0, 5.0), NONE)),
            Some("(still open)".to_owned())
        );
    }
}
