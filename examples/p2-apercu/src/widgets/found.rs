//! The filter of a list by the words typed: the lines that hold them, letters of either case
//! alike, kept from one read to the next and searched again only when the words or the lines
//! change. The list of a file, and every list that searches (the panels, the window of settings,
//! the window of the modules), read their lines through it ([`holds`]).

use std::cell::{Ref, RefCell};
use std::hash::{DefaultHasher, Hash, Hasher};

use super::menu::{Lines, MenuEntry, MenuItem};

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

/// Whether `name` holds the words of `query` (letters of either case alike, the spaces around the
/// words left out); an empty query is held by every name. No allocation.
pub(crate) fn holds(name: &str, query: &str) -> bool {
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
