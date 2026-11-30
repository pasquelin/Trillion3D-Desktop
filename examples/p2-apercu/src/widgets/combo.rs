//! A field that proposes: the one field of text, and under it, while it is edited, the one
//! floating list of what holds the words typed. Two uses: a free entry (a name, a tag, a path:
//! what is typed is kept, a line of the list fills it) and a search with suggestions (the
//! actors to place, the nodes of a palette: Enter takes the line lit). The arrows move in the
//! list, Escape closes it, then puts the text back.

use std::cell::{Ref, RefCell};
use std::hash::{DefaultHasher, Hash, Hasher};

use super::menu::{Level, Lines, Menu, MenuEntry, MenuItem};
use super::surface::Surface;
use super::{Event, FieldKind, Intent, Key, Look, Rect, TextField};
use crate::canvas::Canvas;
use crate::text::Text;

/// The lines of `all` whose words hold `query`, letters of either case alike: read in the table
/// of a [`Finds`] when it holds them, else searched again at each read.
pub(crate) struct Found<'a> {
    /// Every line.
    all: &'a [&'a str],
    /// The words searched.
    query: &'a str,
    /// The indices among all of the lines found, when a table holds them.
    kept: Option<Ref<'a, Vec<usize>>>,
}

/// What a table of the lines found was searched for: where the lines lie, how many, and the
/// digest of the words.
pub(super) type Searched = (usize, usize, u64);

/// The lines found by a list that searches, kept from one read to the next: searched again only
/// when the words or the lines change (other lines, or as many lying elsewhere), never at each
/// image. A caller that rewrites its lines where they lie, as many, gives them anew elsewhere.
#[derive(Clone, Debug, Default)]
pub(crate) struct Finds {
    /// The indices among all of the lines found, and what they were found for.
    table: RefCell<(Vec<usize>, Option<Searched>)>,
}

impl Finds {
    /// The lines of `all` that hold `query`, from the table, searched again first if the words or
    /// the lines changed.
    pub(super) fn of<'a>(&'a self, all: &'a [&'a str], query: &'a str) -> Found<'a> {
        let source = (all.as_ptr().addr(), all.len());
        let kept = self.kept(source, query, |at| holds(all[at], query));
        Found { all, query, kept }
    }

    /// The indices of the lines found among the `count` lines of a source lying at `at`, `found`
    /// saying whether the line at an index holds `query`: from the table, searched again first if
    /// the words or the source changed; `None` without a search, when every line is found and
    /// none need be read to know it.
    pub(super) fn kept(
        &self,
        (at, count): (usize, usize),
        query: &str,
        found: impl Fn(usize) -> bool,
    ) -> Option<Ref<'_, Vec<usize>>> {
        if !searches(query) {
            return None;
        }
        let searched = (at, count, digest(query));
        let held = self.table.borrow().1 == Some(searched);
        if !held && let Ok(mut table) = self.table.try_borrow_mut() {
            let (kept, of) = &mut *table;
            kept.clear();
            kept.extend((0..count).filter(|index| found(*index)));
            *of = Some(searched);
        }
        Ref::filter_map(self.table.borrow(), |(kept, of)| {
            (*of == Some(searched)).then_some(kept)
        })
        .ok()
    }
}

/// Whether `query` searches anything: words that are not all spaces. Without them, every name is
/// held, and a list need not read its names to know it.
pub(super) fn searches(query: &str) -> bool {
    !query.trim().is_empty()
}

/// The digest of the words `query`: what a table of the lines found was searched for.
pub(super) fn digest(query: &str) -> u64 {
    let mut digest = DefaultHasher::new();
    query.hash(&mut digest);
    digest.finish()
}

/// Whether `name` holds the words of `query` (letters of either case alike); an empty query is
/// held by every name.
pub(super) fn holds(name: &str, query: &str) -> bool {
    #[cfg(test)]
    READ.with(|read| read.set(read.get() + 1));
    let query = query.trim();
    query.is_empty()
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
        if let Some(kept) = &self.kept {
            return kept.get(index).copied();
        }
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
        if let Some(kept) = &self.kept {
            return kept.len();
        }
        if !searches(self.query) {
            return self.all.len();
        }
        self.all.iter().filter(|name| self.holds(name)).count()
    }

    fn entry(&self, index: usize) -> MenuEntry<'_> {
        #[cfg(test)]
        READ.with(|read| read.set(read.get() + 1));
        let name = self.source(index).map_or("", |at| self.all[at]);
        MenuEntry::Item(MenuItem::new(name))
    }

    fn plain(&self) -> bool {
        true
    }
}

#[cfg(test)]
thread_local! {
    /// The lines found read, and the names searched, on this thread.
    pub(super) static READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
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
    /// Its selection is to be put on the clipboard ([`Combo::clip`]).
    Copy,
    /// Its selection is to be put on the clipboard ([`Combo::clip`]) and is cut out of its text
    /// (the list follows, as for [`ComboIntent::Edited`]).
    Cut,
}

/// The state of a field that proposes, kept by the caller.
#[derive(Clone, Debug)]
pub(crate) struct Combo {
    /// The one field of text.
    field: TextField,
    /// The list of what is found.
    list: Menu,
    /// The lines found for the words typed.
    finds: Finds,
}

impl Combo {
    /// What the pointer looks like over its field: the bar of text, as over every field typed in.
    pub(crate) fn cursor(&self) -> super::Cursor {
        self.field.cursor()
    }

    /// A field of `kind` showing `text`, holding `capacity` bytes. Off the images.
    pub(crate) fn new(kind: FieldKind, text: &str, capacity: usize) -> Self {
        Self {
            field: TextField::new(kind, text, capacity),
            list: Menu::default(),
            finds: Finds::default(),
        }
    }

    /// Its text.
    pub(crate) fn text(&self) -> &str {
        self.field.text()
    }

    /// What a copy or a cut put on the clipboard.
    pub(crate) fn clip(&self) -> &str {
        self.field.clip()
    }

    /// Whether its list is open.
    pub(crate) fn is_open(&self) -> bool {
        self.list.is_open()
    }

    /// The line of the list `intent` chose, taken into the field at `rect`, if it chose one.
    fn take(
        &mut self,
        intent: Intent,
        (text, look): (&Text, &Look),
        rect: Rect,
        all: &[&str],
    ) -> Option<ComboIntent> {
        let Intent::Chosen(index) = intent else {
            return None;
        };
        let source = self.finds.of(all, self.field.text()).source(index)?;
        self.field.replace(all[source]);
        self.field.event(Event::FocusLost, rect, look, text);
        Some(ComboIntent::Chosen(source))
    }

    /// Takes `event` of the window the field at `rect` is in, its list of `all` in a surface of
    /// its own: the text typed stays in the field, which filters the list; while the list is
    /// open, the arrows and Escape go to it, Enter takes its line lit (or validates the text),
    /// and the wheel closes it.
    pub(crate) fn event_field(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
        all: &[&str],
    ) -> ComboIntent {
        if self.list.is_open() {
            match event {
                Event::Key(Key::Up | Key::Down | Key::Escape, _) => {
                    let found = self.finds.of(all, self.field.text());
                    self.list.event_opener(event, &found);
                    return ComboIntent::None;
                }
                Event::Key(Key::Enter, _) => {
                    let found = self.finds.of(all, self.field.text());
                    let intent = self.list.event_opener(event, &found);
                    drop(found);
                    if let Some(chosen) = self.take(intent, (text, look), rect, all) {
                        return chosen;
                    }
                }
                Event::Wheel(..) => {
                    self.list.close();
                    return ComboIntent::None;
                }
                _ => {}
            }
        }
        self.field_event(event, (text, look), rect)
    }

    /// What its open list of `all` opens over the content, hanging from the field, if open.
    pub(crate) fn surface(&self, (text, look): (&Text, &Look), all: &[&str]) -> Option<Surface> {
        let found = self.finds.of(all, self.field.text());
        self.list.surface((text, look), &found)
    }

    /// Takes `event`, in the pixels of the surface of its list (`size` large), the field at
    /// `rect` in its window.
    pub(crate) fn event_surface(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rect, all): (Rect, &[&str]),
        size: (i64, i64),
    ) -> ComboIntent {
        let found = self.finds.of(all, self.field.text());
        let intent = self
            .list
            .event_surface((Level::List, event), look, &found, size);
        drop(found);
        self.take(intent, (text, look), rect, all)
            .unwrap_or(ComboIntent::None)
    }

    /// Draws its list of `all` at (0, 0) of the canvas of its surface, `size` large.
    pub(crate) fn draw_surface(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        all: &[&str],
        size: (i64, i64),
    ) {
        let found = self.finds.of(all, self.field.text());
        self.list
            .draw_surface((Level::List, canvas), (text, look), &found, size);
    }

    /// Takes `event` for the field at `rect`: its list opens as its text changes.
    fn field_event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
    ) -> ComboIntent {
        match self.field.event(event, rect, look, text) {
            intent @ (Intent::Edited | Intent::Cut) => {
                // Other words, other lines: none lit, from the top.
                self.list.open_under(rect, None);
                if intent == Intent::Cut {
                    ComboIntent::Cut
                } else {
                    ComboIntent::Edited
                }
            }
            Intent::Copy => ComboIntent::Copy,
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
}
