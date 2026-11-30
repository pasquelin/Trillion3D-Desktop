//! A field that proposes: the one field of text, and under it, while it is edited, the one
//! floating list of what holds the words typed. Two uses: a free entry (a name, a tag, a path:
//! what is typed is kept, a line of the list fills it) and a search with suggestions (the
//! actors to place, the nodes of a palette: Enter takes the line lit). The arrows move in the
//! list, Escape closes it, then puts the text back.

use super::menu::{Lines, Menu, MenuEntry, MenuItem};
use super::{Event, FieldKind, Intent, Key, Look, Rect, TextField};
use crate::canvas::Canvas;
use crate::text::Text;

/// The lines of `all` whose words hold `query`, letters of either case alike, read one by one:
/// no list is built.
pub(crate) struct Found<'a> {
    /// Every line.
    pub(crate) all: &'a [&'a str],
    /// The words searched.
    pub(crate) query: &'a str,
}

/// Whether `query` searches anything: words that are not all spaces. Without them, every name is
/// held, and a list need not read its names to know it.
pub(super) fn searches(query: &str) -> bool {
    !query.trim().is_empty()
}

/// Whether `name` holds the words of `query` (letters of either case alike); an empty query is
/// held by every name.
pub(super) fn holds(name: &str, query: &str) -> bool {
    let query = query.trim();
    !searches(query)
        || name
            .char_indices()
            .any(|(at, _)| starts_alike(&name[at..], query))
}

impl Found<'_> {
    /// Whether `name` holds the query.
    fn holds(&self, name: &str) -> bool {
        holds(name, self.query)
    }

    /// The index among all the lines of the line found at `index`.
    pub(crate) fn source(&self, index: usize) -> Option<usize> {
        if !searches(self.query) {
            return (index < self.all.len()).then_some(index);
        }
        self.all
            .iter()
            .enumerate()
            .filter(|(_, name)| self.holds(name))
            .nth(index)
            .map(|(at, _)| at)
    }
}

impl Lines for Found<'_> {
    fn count(&self) -> usize {
        if !searches(self.query) {
            return self.all.len();
        }
        self.all.iter().filter(|name| self.holds(name)).count()
    }

    fn entry(&self, index: usize) -> MenuEntry<'_> {
        let name = self.source(index).map_or("", |at| self.all[at]);
        MenuEntry::Item(MenuItem::new(name))
    }
}

/// Whether `text` starts with `query`, letters of either case alike.
fn starts_alike(text: &str, query: &str) -> bool {
    let mut text = text.chars().flat_map(char::to_lowercase);
    query
        .chars()
        .flat_map(char::to_lowercase)
        .all(|wanted| text.next() == Some(wanted))
}

/// What a field that proposes means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ComboIntent {
    /// Nothing to do.
    None,
    /// Its text changed (the list follows).
    Edited,
    /// The line at the index among all is taken.
    Chosen(usize),
    /// Its text is validated as typed (a free entry).
    Submitted,
    /// It is put back as it was.
    Reverted,
}

/// The state of a field that proposes, kept by the caller.
#[derive(Clone, Debug)]
pub(crate) struct Combo {
    /// The one field of text.
    field: TextField,
    /// The list of what is found.
    list: Menu,
}

impl Combo {
    /// A field of `kind` showing `text`, holding `capacity` bytes. Off the images.
    pub(crate) fn new(kind: FieldKind, text: &str, capacity: usize) -> Self {
        Self {
            field: TextField::new(kind, text, capacity),
            list: Menu::default(),
        }
    }

    /// Its text.
    pub(crate) fn text(&self) -> &str {
        self.field.text()
    }

    /// Whether its list is open.
    pub(crate) fn is_open(&self) -> bool {
        self.list.is_open()
    }

    /// Takes `event` for the field at `rect`, its list of `all` within `bounds`.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
        all: &[&str],
        bounds: Rect,
    ) -> ComboIntent {
        let found = Found {
            all,
            query: self.field.text(),
        };
        let list = self.list.rect(text, look, &found, bounds);
        let to_list = list.is_some_and(|list| match event {
            Event::Key(Key::Up | Key::Down | Key::Enter | Key::Escape, _) => true,
            Event::Down(point, _) | Event::Up(point, _) | Event::Move(point, _) => {
                list.contains(point)
            }
            _ => false,
        });
        if to_list {
            let intent = self.list.event(event, text, look, &found, bounds);
            if let Intent::Chosen(index) = intent
                && let Some(source) = found.source(index)
            {
                self.field.replace(all[source]);
                self.field.event(Event::FocusLost, rect, look, text);
                return ComboIntent::Chosen(source);
            }
            // Enter with no line lit validates what is typed; Escape closes the list first.
            if !matches!(event, Event::Key(Key::Enter, _)) {
                return ComboIntent::None;
            }
        }
        match self.field.event(event, rect, look, text) {
            Intent::Edited => {
                if !self.list.is_open() {
                    self.list.open_under(rect, None);
                }
                ComboIntent::Edited
            }
            Intent::Submitted => {
                self.list.close();
                ComboIntent::Submitted
            }
            Intent::Reverted => {
                self.list.close();
                ComboIntent::Reverted
            }
            _ => ComboIntent::None,
        }
    }

    /// Draws the field at `rect`, `placeholder` while it is empty.
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        placeholder: &str,
    ) {
        self.field.draw(canvas, text, look, rect, placeholder);
    }

    /// Draws its open list of `all` within `bounds`, after everything else.
    pub(crate) fn draw_list(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        all: &[&str],
        bounds: Rect,
    ) {
        let found = Found {
            all,
            query: self.field.text(),
        };
        self.list.draw(canvas, text, look, &found, bounds);
    }
}
