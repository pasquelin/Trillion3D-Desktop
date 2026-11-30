//! A line of text being edited: its text, the caret and the selection, in storage reserved once.
//! It refuses what would outgrow its storage, so that editing never allocates.

use super::{Intent, Key, Mods, Rect};
use crate::canvas::{Canvas, Pixel};
use crate::text::{Style, Text};

/// A line of text being edited.
#[derive(Clone, Debug)]
pub(crate) struct Edit {
    /// The text.
    text: String,
    /// The text when the edit began, put back when it is undone.
    before: String,
    /// The text last copied or cut, for the caller to put on the clipboard.
    clip: String,
    /// The caret, a byte of the text on a boundary of a character.
    caret: usize,
    /// The other end of the selection; the caret when nothing is selected.
    anchor: usize,
    /// The first byte of the text shown: a text wider than its field scrolls to keep the caret.
    scroll: usize,
}

/// The intents of an edit, before the field turns them into its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edited {
    /// Nothing changed in the text.
    Nothing,
    /// The text changed.
    Changed,
    /// The selection is to be copied.
    Copy,
    /// The selection was cut: it is in [`Edit::clip`], and gone from the text.
    Cut,
}

impl Edit {
    /// An empty line that holds up to `capacity` bytes. Off the images: it allocates its storage.
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            text: String::with_capacity(capacity),
            before: String::with_capacity(capacity),
            clip: String::with_capacity(capacity),
            caret: 0,
            anchor: 0,
            scroll: 0,
        }
    }

    /// The text.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// The text last copied or cut.
    pub(crate) fn clip(&self) -> &str {
        &self.clip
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

    /// Keeps the selection in the clip.
    fn copy_selection(&mut self) {
        let (start, end) = self.range();
        self.clip.clear();
        let Self { text, clip, .. } = self;
        push_within(clip, &text[start..end]);
    }

    /// Inserts `typed` at the caret in place of the selection, what fits of it.
    pub(crate) fn insert(&mut self, typed: &str) -> bool {
        let removed = self.remove_selection();
        let room = self.text.capacity() - self.text.len();
        let fitting = &typed[..floor_boundary(typed, room)];
        // A line has no line breaks: a pasted text keeps what comes before its first.
        let fitting = fitting.split(['\n', '\r']).next().unwrap_or_default();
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
            Key::Letter(letter) if mods.command => match letter.to_ascii_lowercase() {
                'a' => {
                    self.select_all();
                    Edited::Nothing
                }
                // Nothing selected, nothing copied: the clipboard keeps what it holds.
                'c' if self.range().0 != self.range().1 => {
                    self.copy_selection();
                    Edited::Copy
                }
                'x' if self.range().0 != self.range().1 => {
                    self.copy_selection();
                    self.remove_selection();
                    Edited::Cut
                }
                _ => Edited::Nothing,
            },
            _ => Edited::Nothing,
        }
    }

    /// The byte of the text nearest the point `x` (in pixels) of a line drawn from `left` in
    /// `style`, as shown from its scroll (a scroll the text no longer reaches, after an edit not
    /// drawn yet, is read from the boundary before it). The widths only grow: the walk stops at
    /// the first one past `x`.
    pub(crate) fn hit(&self, text: &Text, style: Style, left: i64, x: f32) -> usize {
        let scroll = floor_boundary(&self.text, self.scroll);
        let shown = &self.text[scroll..];
        let mut best = (0, f32::INFINITY);
        let mut at = 0;
        loop {
            let reach = left as f32 + text.width(style, &shown[..at]) as f32;
            let distance = (reach - x).abs();
            if distance < best.1 {
                best = (at, distance);
            }
            if at >= shown.len() || reach >= x {
                break;
            }
            at = next_boundary(shown, at);
        }
        scroll + best.0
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
        // Scroll so that the caret is inside, and no further than needed.
        self.scroll = floor_boundary(&self.text, self.scroll.min(self.caret));
        while self.scroll < self.caret
            && text.width(style, &self.text[self.scroll..self.caret]) > inner.w
        {
            self.scroll = next_boundary(&self.text, self.scroll);
        }
        while self.scroll > 0
            && text.width(
                style,
                &self.text[previous_boundary(&self.text, self.scroll)..],
            ) <= inner.w
        {
            self.scroll = previous_boundary(&self.text, self.scroll);
        }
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
            Self::Copy => Intent::Copy,
            Self::Cut => Intent::Cut,
        }
    }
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
    use super::*;

    const NONE: Mods = Mods {
        shift: false,
        command: false,
        alt: false,
    };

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
        edit.key(
            Key::Right,
            Mods {
                shift: true,
                ..NONE
            },
        );
        assert_eq!(selected(&edit), "S");
        edit.insert("Z");
        assert_eq!(edit.text(), "Zcne");
        edit.key(Key::End, NONE);
        edit.key(Key::Delete, NONE);
        assert_eq!(edit.text(), "Zcne");
        assert_eq!(
            edit.key(
                Key::Letter('a'),
                Mods {
                    command: true,
                    ..NONE
                }
            ),
            Edited::Nothing
        );
        assert_eq!(selected(&edit), "Zcne");
        assert_eq!(
            edit.key(
                Key::Letter('x'),
                Mods {
                    command: true,
                    ..NONE
                }
            ),
            Edited::Cut
        );
        assert_eq!((edit.text(), edit.clip()), ("", "Zcne"));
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
