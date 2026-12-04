//! A line of text being edited: its text, the caret and the selection, in storage reserved once.
//! It refuses what would outgrow its storage, so that editing never allocates. Command-C copies
//! the selection and Command-X cuts it to the system's clipboard ([`super::clipboard`]);
//! Command-V reaches a control as the text of the clipboard given ([`key_event`]), so that a
//! field filters a text pasted as it filters one typed.

use super::{Event, Intent, Key, Mods, Rect, clipboard};
use crate::canvas::{Canvas, Pixel};
use crate::text::{Style, Text};

/// A line of text being edited.
#[derive(Clone, Debug)]
pub(crate) struct Edit {
    /// The text.
    text: String,
    /// The text when the edit began, put back when it is undone.
    before: String,
    /// The caret, a byte of the text on a boundary of a character.
    caret: usize,
    /// The other end of the selection; the caret when nothing is selected.
    anchor: usize,
    /// The first byte of the text shown: a text wider than its field scrolls to keep the caret.
    scroll: usize,
    /// Whether it keeps the line breaks given to it (a text of several lines); a line keeps what
    /// comes before the first.
    breaks: bool,
}

/// The intents of an edit, before the field turns them into its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edited {
    /// Nothing changed in the text.
    Nothing,
    /// The text changed.
    Changed,
}

impl Edit {
    /// An empty line that holds up to `capacity` bytes. Off the images: it allocates its storage.
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            text: String::with_capacity(capacity),
            before: String::with_capacity(capacity),
            caret: 0,
            anchor: 0,
            scroll: 0,
            breaks: false,
        }
    }

    /// The same, keeping the line breaks given to it: a text of several lines.
    pub(crate) fn keeping_breaks(self) -> Self {
        Self {
            breaks: true,
            ..self
        }
    }

    /// The caret and the selection, from its start to its end, in bytes.
    pub(super) fn caret_and_range(&self) -> (usize, (usize, usize)) {
        (self.caret, self.range())
    }

    /// The text.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// The caret, the other end of the selection and the first byte shown: what is seen of an
    /// edit besides its text.
    pub(super) fn marks(&self) -> (usize, usize, usize) {
        (self.caret, self.anchor, self.scroll)
    }

    /// The selection, from its start to its end, in bytes.
    fn range(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    /// Replaces the text with `text` (cut to the storage), the caret at its end, nothing selected.
    pub(crate) fn set(&mut self, text: &str) {
        self.text.clear();
        push_within(&mut self.text, text);
        self.caret = self.text.len();
        self.anchor = self.caret;
        self.scroll = 0;
    }

    /// Begins an edit: the text is kept to be put back, and all of it is selected.
    pub(crate) fn begin(&mut self) {
        self.keep();
        self.scroll = 0;
        self.select_all();
    }

    /// Keeps the text as it is now as the one an undo puts back (a search validated stays in
    /// its field, edited still).
    pub(crate) fn keep(&mut self) {
        self.before.clear();
        push_within(&mut self.before, &self.text);
    }

    /// Whether the text is not the one of when the edit began: an edit left as it was changed
    /// nothing.
    pub(crate) fn changed(&self) -> bool {
        self.text != self.before
    }

    /// Puts back the text of when the edit began.
    pub(crate) fn revert(&mut self) {
        self.text.clear();
        let Self { text, before, .. } = self;
        push_within(text, before);
        self.caret = self.text.len();
        self.anchor = self.caret;
        self.scroll = 0;
    }

    /// Selects all the text.
    pub(crate) fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
    }

    /// Places the caret at `at` (a byte of the text), the selection grown to it with `extend`.
    pub(crate) fn place(&mut self, at: usize, extend: bool) {
        self.caret = floor_boundary(&self.text, at);
        if !extend {
            self.anchor = self.caret;
        }
    }

    /// Removes the selection and gives whether there was one.
    fn remove_selection(&mut self) -> bool {
        let (start, end) = self.range();
        if start == end {
            return false;
        }
        self.text.replace_range(start..end, "");
        self.caret = start;
        self.anchor = start;
        true
    }

    /// Puts the selection on the clipboard.
    fn copy_selection(&self) {
        let (start, end) = self.range();
        clipboard::put(&self.text[start..end]);
    }

    /// Inserts `typed` at the caret in place of the selection, what fits of it.
    pub(crate) fn insert(&mut self, typed: &str) -> bool {
        let removed = self.remove_selection();
        let room = self.text.capacity() - self.text.len();
        let fitting = &typed[..floor_boundary(typed, room)];
        // A line has no line breaks: a pasted text keeps what comes before its first.
        let fitting = if self.breaks {
            fitting
        } else {
            fitting.split(['\n', '\r']).next().unwrap_or_default()
        };
        if fitting.is_empty() {
            return removed;
        }
        self.text.insert_str(self.caret, fitting);
        self.caret += fitting.len();
        self.anchor = self.caret;
        true
    }

    /// Applies `key` with `mods`.
    pub(crate) fn key(&mut self, key: Key, mods: Mods) -> Edited {
        let extend = mods.shift;
        match key {
            Key::Backspace | Key::Delete => {
                if self.remove_selection() {
                    return Edited::Changed;
                }
                let (start, end) = if key == Key::Backspace {
                    (previous_boundary(&self.text, self.caret), self.caret)
                } else {
                    (self.caret, next_boundary(&self.text, self.caret))
                };
                if start == end {
                    return Edited::Nothing;
                }
                self.text.replace_range(start..end, "");
                self.caret = start;
                self.anchor = start;
                Edited::Changed
            }
            Key::Left => {
                let (start, end) = self.range();
                let to = if start != end && !extend {
                    start
                } else {
                    previous_boundary(&self.text, self.caret)
                };
                self.place(to, extend);
                Edited::Nothing
            }
            Key::Right => {
                let (start, end) = self.range();
                let to = if start != end && !extend {
                    end
                } else {
                    next_boundary(&self.text, self.caret)
                };
                self.place(to, extend);
                Edited::Nothing
            }
            Key::Home => {
                self.place(0, extend);
                Edited::Nothing
            }
            Key::End => {
                self.place(self.text.len(), extend);
                Edited::Nothing
            }
            // The letter in its small case, as the host reads every key ([`super::small_letter`]).
            Key::Letter(letter) if mods.command => match letter {
                'a' => {
                    self.select_all();
                    Edited::Nothing
                }
                // Nothing selected, nothing copied: the clipboard keeps what it holds.
                'c' if self.range().0 != self.range().1 => {
                    self.copy_selection();
                    Edited::Nothing
                }
                'x' if self.range().0 != self.range().1 => {
                    self.copy_selection();
                    self.remove_selection();
                    Edited::Changed
                }
                _ => Edited::Nothing,
            },
            _ => Edited::Nothing,
        }
    }

    /// The byte of the text nearest the point `x` (in pixels) of a line drawn from `left` in
    /// `style`, as shown from its scroll (a scroll the text no longer reaches, after an edit not
    /// drawn yet, is read from the boundary before it). The line shown is laid out once.
    pub(crate) fn hit(&self, text: &Text, style: Style, left: i64, x: f32) -> usize {
        let scroll = floor_boundary(&self.text, self.scroll);
        scroll + text.nearest(style, &self.text[scroll..], x - left as f32)
    }

    /// Draws the line in `inner` (its text, and its selection and its caret of `caret` pixels
    /// when focused), the text in `color`, the selection in `selection`; the text scrolls to keep
    /// the caret inside.
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        text: &Text,
        style: Style,
        inner: Rect,
        (color, selection): (Pixel, Pixel),
        caret: Option<i64>,
    ) {
        // Scroll so that the caret is inside, and no further than needed: the first start from
        // which the text up to the caret fits, then back to the first from which all of the rest
        // fits. Each is checked once where it stands (an image with nothing changed measures
        // twice), else found by halving.
        let words = self.text.as_str();
        let fits_to =
            |end: usize| move |start: usize| text.width(style, &words[start..end]) <= inner.w;
        let mut scroll = floor_boundary(words, self.scroll.min(self.caret));
        let to_caret = fits_to(self.caret);
        if scroll < self.caret && !to_caret(scroll) {
            scroll = first_fitting(words, (next_boundary(words, scroll), self.caret), to_caret);
        }
        let to_end = fits_to(words.len());
        if scroll > 0 && to_end(previous_boundary(words, scroll)) {
            scroll = first_fitting(words, (0, previous_boundary(words, scroll)), to_end);
        }
        self.scroll = scroll;
        let shown = text.fit(style, &self.text[self.scroll..], inner.w);
        let top = text.centred(style, inner.y, inner.h);
        let line = text.line_height(style);
        let x_of = |byte: usize| {
            let byte = byte.clamp(self.scroll, self.scroll + shown.len());
            inner.x + text.width(style, &self.text[self.scroll..byte])
        };
        if caret.is_some() {
            let (start, end) = self.range();
            if start != end {
                let (left, right) = (x_of(start), x_of(end));
                canvas.fill(left, top, right - left, line, selection);
            }
        }
        text.draw(canvas, (inner.x, top), style, color, shown);
        if let Some(width) = caret {
            canvas.fill(x_of(self.caret), top, width, line, color);
        }
    }
}

impl Edited {
    /// The intent of a field for this edit.
    pub(crate) fn intent(self) -> Intent {
        match self {
            Self::Nothing => Intent::None,
            Self::Changed => Intent::Edited,
        }
    }
}

/// The event `key` held with `mods` gives the control with the keys: Command-V the text of the
/// clipboard, kept in `pasted`, as a text typed (a field takes it in place of its selection, what
/// fits of it; a field of a number refuses it when it holds what no number holds); any other key,
/// and Command-V when the clipboard holds no text, the key itself. The clipboard is read only for
/// Command-V.
pub(crate) fn key_event(key: Key, mods: Mods, pasted: &mut Option<String>) -> Event<'_> {
    if mods.command && key == Key::Letter('v') {
        *pasted = clipboard::text();
        if let Some(text) = pasted.as_deref() {
            return Event::Text(text);
        }
    }
    Event::Key(key, mods)
}

/// Pushes what of `text` fits the storage of `into` (cut on a boundary of a character).
fn push_within(into: &mut String, text: &str) {
    let room = into.capacity() - into.len();
    into.push_str(&text[..floor_boundary(text, room)]);
}

/// The largest boundary of a character of `text` at or before `at`.
fn floor_boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The first boundary of a character of `line` from `from` to `to` that `fits`, by halving: what
/// fits from a boundary fits from every one after it, and `to` is taken when nothing before it
/// fits.
fn first_fitting(line: &str, (from, to): (usize, usize), fits: impl Fn(usize) -> bool) -> usize {
    let (mut low, mut high) = (from, to);
    while low < high {
        let middle = floor_boundary(line, low + (high - low) / 2);
        if fits(middle) {
            high = middle;
        } else {
            low = next_boundary(line, middle);
        }
    }
    low
}

/// The boundary of the character before `at`.
fn previous_boundary(text: &str, at: usize) -> usize {
    text[..at.min(text.len())]
        .char_indices()
        .next_back()
        .map_or(0, |(index, _)| index)
}

/// The boundary of the character after `at`.
fn next_boundary(text: &str, at: usize) -> usize {
    text[at.min(text.len())..]
        .chars()
        .next()
        .map_or(text.len(), |character| at + character.len_utf8())
}

#[cfg(test)]
mod tests {
    use super::super::test_kit::{self, COMMAND, NONE, SHIFT};
    use super::*;
    use crate::canvas::rgb;

    /// The first byte shown of `line` for the caret at `caret` in `room` pixels, a character at a
    /// time: what the scroll found by halving must give.
    fn scroll_by_steps(text: &Text, style: Style, line: &str, caret: usize, room: i64) -> usize {
        let mut scroll = 0;
        while scroll < caret && text.width(style, &line[scroll..caret]) > room {
            scroll = next_boundary(line, scroll);
        }
        while scroll > 0 && text.width(style, &line[previous_boundary(line, scroll)..]) <= room {
            scroll = previous_boundary(line, scroll);
        }
        scroll
    }

    #[test]
    fn a_long_line_scrolls_to_its_caret_laying_out_few_of_its_starts() {
        let text = test_kit::text(1.0);
        let style = Style::Body;
        let mut canvas = test_kit::canvas(200, 40);
        let words = "Un nom de matière bien plus long que le champ qui le montre, écrit en entier ";
        let mut edit = Edit::with_capacity(128);
        edit.insert(words);
        edit.insert(words);
        let line = edit.text().to_owned();
        for (caret, room) in [(line.len(), 120), (40, 120), (line.len(), 60), (3, 30)] {
            let mut edit = Edit::with_capacity(128);
            edit.set(&line);
            edit.place(floor_boundary(&line, caret), false);
            let before = text.shaped();
            edit.draw(
                &mut canvas,
                &text,
                style,
                Rect::new(0, 0, room, 30),
                (rgb(0, 0, 0), rgb(9, 9, 9)),
                Some(1),
            );
            let laid = text.shaped() - before;
            assert!(
                laid < line.len() * 12,
                "{caret}, {room}: {laid} bytes laid out"
            );
            let wanted = scroll_by_steps(&text, style, &line, edit.caret, room);
            assert_eq!(edit.scroll, wanted, "{caret}, {room}");
        }
    }

    /// The text selected.
    fn selected(edit: &Edit) -> &str {
        let (start, end) = edit.range();
        &edit.text()[start..end]
    }

    #[test]
    fn typing_moving_and_removing_keep_the_boundaries_of_characters() {
        let mut edit = Edit::with_capacity(16);
        assert!(edit.insert("Scène"));
        assert_eq!(edit.text(), "Scène");
        edit.key(Key::Left, NONE);
        edit.key(Key::Left, NONE);
        edit.key(Key::Backspace, NONE);
        assert_eq!(edit.text(), "Scne");
        edit.key(Key::Home, NONE);
        edit.key(Key::Right, SHIFT);
        assert_eq!(selected(&edit), "S");
        edit.insert("Z");
        assert_eq!(edit.text(), "Zcne");
        edit.key(Key::End, NONE);
        edit.key(Key::Delete, NONE);
        assert_eq!(edit.text(), "Zcne");
        assert_eq!(edit.key(Key::Letter('a'), COMMAND), Edited::Nothing);
        assert_eq!(selected(&edit), "Zcne");
        assert_eq!(edit.key(Key::Letter('x'), COMMAND), Edited::Changed);
        assert_eq!(edit.text(), "");
        assert_eq!(clipboard::text().as_deref(), Some("Zcne"));
    }

    /// The text of `event`, if it gives one.
    fn given(event: Event<'_>) -> Option<&str> {
        match event {
            Event::Text(text) => Some(text),
            _ => None,
        }
    }

    #[test]
    fn a_cut_text_is_pasted_back_in_place_of_the_selection() {
        let mut edit = Edit::with_capacity(32);
        edit.set("Sol de pierre");
        edit.place(4, false);
        edit.place(13, true);
        assert_eq!(edit.key(Key::Letter('x'), COMMAND), Edited::Changed);
        assert_eq!(edit.text(), "Sol ");
        let mut pasted = None;
        let event = key_event(Key::Letter('v'), COMMAND, &mut pasted);
        assert_eq!(given(event), Some("de pierre"));
        edit.insert("de pierre");
        assert_eq!(edit.text(), "Sol de pierre");
        // Pasted over a selection, the text takes its place.
        edit.place(0, false);
        edit.place(3, true);
        assert_eq!(edit.key(Key::Letter('c'), COMMAND), Edited::Nothing);
        edit.place(4, false);
        edit.place(13, true);
        let mut pasted = None;
        let typed = given(key_event(Key::Letter('v'), COMMAND, &mut pasted)).map(str::to_owned);
        assert!(edit.insert(typed.as_deref().unwrap_or_default()));
        assert_eq!(edit.text(), "Sol Sol");
    }

    #[test]
    fn nothing_selected_copies_nothing_and_an_empty_clipboard_pastes_nothing() {
        let mut pasted = None;
        let event = key_event(Key::Letter('v'), COMMAND, &mut pasted);
        assert_eq!(event, Event::Key(Key::Letter('v'), COMMAND));
        let mut edit = Edit::with_capacity(16);
        edit.set("Main");
        for key in ['c', 'x'] {
            assert_eq!(edit.key(Key::Letter(key), COMMAND), Edited::Nothing);
        }
        assert_eq!((edit.text(), clipboard::text()), ("Main", None));
        // A key that is not Command-V never reads the clipboard: it stays the key.
        clipboard::put("Sol");
        let event = key_event(Key::Letter('v'), NONE, &mut pasted);
        assert_eq!(event, Event::Key(Key::Letter('v'), NONE));
        assert_eq!(pasted, None);
    }

    #[test]
    fn the_storage_bounds_what_is_typed_and_nothing_grows() {
        let mut edit = Edit::with_capacity(8);
        let capacity = edit.text.capacity();
        edit.insert("éééééééééé");
        assert!(edit.text().len() <= capacity && edit.text().is_char_boundary(edit.text().len()));
        edit.set("a line\nand another");
        assert_eq!(edit.text(), "a line\na");
        assert_eq!(edit.text.capacity(), capacity);
        edit.begin();
        edit.insert("x");
        edit.revert();
        assert_eq!(edit.text.capacity(), capacity);
    }
}
