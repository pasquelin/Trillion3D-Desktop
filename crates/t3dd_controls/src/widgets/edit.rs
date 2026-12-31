//! A line of text being edited: its text, the caret and the selection, in storage reserved once.
//! It refuses what would outgrow its storage, so that editing never allocates. Command-C copies
//! the selection and Command-X cuts it to the system's clipboard ([`super::clipboard`]);
//! Command-V pastes from it in place of the selection, as a text typed: a line takes its first
//! line, a tab becomes a space, the other signs that are not written are left out, and a field of
//! a number refuses it whole when it holds what no number holds. Command-V reaches every other
//! control as the key it is.

use super::number::in_a_number;
use super::{Intent, Key, Mods, Rect, clipboard};
use crate::canvas::{Canvas, Pixel};
use crate::text::{Style, Text};

/// A line of text being edited.
#[derive(Clone, Debug)]
pub struct Edit {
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
    /// The decimal sign of the number it holds, when it takes only what a number holds (the field
    /// of a number); none for any text.
    number: Option<char>,
}

/// The intents of an edit, before the field turns them into its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edited {
    /// Nothing changed in the text.
    Nothing,
    /// The text changed.
    Changed,
}

impl Edit {
    /// An empty line that holds up to `capacity` bytes. Off the images: it allocates its storage.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            text: String::with_capacity(capacity),
            before: String::with_capacity(capacity),
            caret: 0,
            anchor: 0,
            scroll: 0,
            breaks: false,
            number: None,
        }
    }

    /// Takes only what a number holds, its decimal sign `sign` (the sign of the regional format,
    /// which may change): a text typed or pasted that holds anything else is refused whole.
    pub fn take_numbers(&mut self, sign: char) {
        self.number = Some(sign);
    }

    /// The same, keeping the line breaks given to it: a text of several lines.
    pub fn keeping_breaks(self) -> Self {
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
    pub fn text(&self) -> &str {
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

    /// Makes room for `text` whole, when it is longer than the capacity: what is shown is then never
    /// a value cut short.
    pub fn make_room_for(&mut self, text: &str) {
        self.text
            .reserve(text.len().saturating_sub(self.text.len()));
    }

    /// Replaces the text with `text` (cut to the storage), the caret at its end, nothing selected.
    pub fn set(&mut self, text: &str) {
        self.text.clear();
        push_within(&mut self.text, text);
        self.caret = self.text.len();
        self.anchor = self.caret;
        self.scroll = 0;
    }

    /// Begins an edit: the text is kept to be put back, and all of it is selected.
    pub fn begin(&mut self) {
        self.keep();
        self.scroll = 0;
        self.select_all();
    }

    /// Keeps the text as it is now as the one an undo puts back (a search validated stays in
    /// its field, edited still).
    pub fn keep(&mut self) {
        self.before.clear();
        push_within(&mut self.before, &self.text);
    }

    /// Whether the text is not the one of when the edit began: an edit left as it was changed
    /// nothing.
    pub fn changed(&self) -> bool {
        self.text != self.before
    }

    /// Puts back the text of when the edit began.
    pub fn revert(&mut self) {
        self.text.clear();
        let Self { text, before, .. } = self;
        push_within(text, before);
        self.caret = self.text.len();
        self.anchor = self.caret;
        self.scroll = 0;
    }

    /// Selects all the text.
    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
    }

    /// Places the caret at `at` (a byte of the text), the selection grown to it with `extend`.
    pub fn place(&mut self, at: usize, extend: bool) {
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

    /// Pastes the text of the clipboard in place of the selection, as a text typed, reading no
    /// more of it than the room left with the selection gone ([`pasted`]).
    fn paste(&mut self) -> Edited {
        let (start, end) = self.range();
        let room = self.text.capacity() - self.text.len() + (end - start);
        let number = self.number.is_some();
        // A number reads past the blanks before it: they never take its room.
        let Some(held) = clipboard::text(room, number) else {
            return Edited::Nothing;
        };
        let pasted = pasted(&held, self.breaks, number);
        // Nothing kept of it (blanks, signs not written): nothing changes, the selection stays.
        if !pasted.is_empty() && self.insert(&pasted) {
            Edited::Changed
        } else {
            Edited::Nothing
        }
    }

    /// Inserts `typed` at the caret in place of the selection, what fits of it; for a number,
    /// nothing (the selection kept) when it holds what no number holds.
    pub fn insert(&mut self, typed: &str) -> bool {
        if let Some(sign) = self.number
            && !typed.chars().all(|one| in_a_number(one, sign))
        {
            return false;
        }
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
    pub fn key(&mut self, key: Key, mods: Mods) -> Edited {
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
                'v' => self.paste(),
                _ => Edited::Nothing,
            },
            _ => Edited::Nothing,
        }
    }

    /// The byte of the text nearest the point `x` (in pixels) of a line drawn from `left` in
    /// `style`, as shown from its scroll (a scroll the text no longer reaches, after an edit not
    /// drawn yet, is read from the boundary before it). The line shown is laid out once.
    pub fn hit(&self, text: &Text, style: Style, left: i64, x: f32) -> usize {
        let scroll = floor_boundary(&self.text, self.scroll);
        scroll + text.nearest(style, &self.text[scroll..], x - left as f32)
    }

    /// Draws the line in `inner` (its text, and its selection and its caret of `caret` pixels
    /// when focused), the text in `color`, the selection in `selection`; the text scrolls to keep
    /// the caret inside.
    pub fn draw(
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
    pub fn intent(self) -> Intent {
        match self {
            Self::Nothing => Intent::None,
            Self::Changed => Intent::Edited,
        }
    }
}

/// Fixed (standard): the signs of Unicode that end a line besides a break and a return: the next
/// line of old terminals, the separators of lines and of paragraphs.
const OTHER_LINE_ENDS: [char; 3] = ['\u{85}', '\u{2028}', '\u{2029}'];

/// The text `held` on the clipboard as a field takes it: of a line (not `breaks`), its first line;
/// a tab a space; of several lines, a return alone a break, the return of a return and a break
/// left out, the other ends of a line ([`OTHER_LINE_ENDS`]) a break; the other signs that are not
/// written left out; for a number, the spaces around it too.
fn pasted(held: &str, breaks: bool, number: bool) -> String {
    let held = if breaks {
        held
    } else {
        held.split(|one| matches!(one, '\n' | '\r') || OTHER_LINE_ENDS.contains(&one))
            .next()
            .unwrap_or_default()
    };
    let held = if number { held.trim() } else { held };
    let mut chars = held.chars().peekable();
    let mut kept = String::with_capacity(held.len());
    while let Some(one) = chars.next() {
        match one {
            '\t' => kept.push(' '),
            '\n' => kept.push('\n'),
            one if OTHER_LINE_ENDS.contains(&one) => kept.push('\n'),
            // A return alone breaks the line; the return of a pair with a break leaves it to it.
            '\r' if chars.peek() != Some(&'\n') => kept.push('\n'),
            one if one.is_control() => {}
            one => kept.push(one),
        }
    }
    kept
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
        let middle = floor_boundary(line, low.midpoint(high));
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
        assert_eq!(clipboard::text(64, false).as_deref(), Some("Zcne"));
    }

    /// The next line of old terminals and the separators of lines and of paragraphs end a line as
    /// a break does: a field of a line keeps what is before, a field of several lines breaks there.
    #[test]
    fn every_end_of_a_line_ends_a_line_pasted() {
        for end in OTHER_LINE_ENDS {
            let held = format!("Sol{end}pierre");
            assert_eq!(pasted(&held, false, false), "Sol", "{end:?}");
            assert_eq!(pasted(&held, true, false), "Sol\npierre", "{end:?}");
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
        assert_eq!(edit.key(Key::Letter('v'), COMMAND), Edited::Changed);
        assert_eq!(edit.text(), "Sol de pierre");
        // Pasted over a selection, the text takes its place.
        edit.place(0, false);
        edit.place(3, true);
        assert_eq!(edit.key(Key::Letter('c'), COMMAND), Edited::Nothing);
        edit.place(4, false);
        edit.place(13, true);
        assert_eq!(edit.key(Key::Letter('v'), COMMAND), Edited::Changed);
        assert_eq!(edit.text(), "Sol Sol");
        // V without Command is no paste.
        assert_eq!(edit.key(Key::Letter('v'), NONE), Edited::Nothing);
    }

    #[test]
    fn nothing_selected_copies_nothing_and_an_empty_clipboard_pastes_nothing() {
        let mut edit = Edit::with_capacity(16);
        edit.set("Main");
        edit.select_all();
        assert_eq!(edit.key(Key::Letter('v'), COMMAND), Edited::Nothing);
        assert_eq!(edit.text(), "Main", "the selection kept");
        edit.place(4, false);
        for key in ['c', 'x'] {
            assert_eq!(edit.key(Key::Letter(key), COMMAND), Edited::Nothing);
        }
        assert_eq!((edit.text(), clipboard::text(64, false)), ("Main", None));
    }

    #[test]
    fn a_paste_takes_one_line_without_tabs_nor_signs_unwritten_and_no_more_than_its_room() {
        clipboard::put("un\tdeux\r\ntrois\u{7}");
        let mut line = Edit::with_capacity(32);
        assert_eq!(line.key(Key::Letter('v'), COMMAND), Edited::Changed);
        assert_eq!(line.text(), "un deux");
        let mut lines = Edit::with_capacity(32).keeping_breaks();
        lines.key(Key::Letter('v'), COMMAND);
        assert_eq!(lines.text(), "un deux\ntrois");
        // A long text fills the room and never more.
        clipboard::put(&"é".repeat(400));
        let mut small = Edit::with_capacity(8);
        small.key(Key::Letter('v'), COMMAND);
        assert_eq!(small.text(), "éééé");
    }

    #[test]
    fn a_number_takes_a_pasted_number_on_its_first_line_and_refuses_a_word_whole() {
        let mut number = Edit::with_capacity(32);
        number.take_numbers('.');
        number.set("1");
        number.select_all();
        clipboard::put(" 2.5 \n3");
        assert_eq!(number.key(Key::Letter('v'), COMMAND), Edited::Changed);
        assert_eq!(number.text(), "2.5");
        number.select_all();
        clipboard::put("forêt");
        assert_eq!(number.key(Key::Letter('v'), COMMAND), Edited::Nothing);
        assert_eq!(number.text(), "2.5", "refused, the selection kept");
        assert!(!number.insert("a"), "a letter typed is refused too");
    }

    #[test]
    fn a_paste_that_keeps_nothing_changes_nothing_and_blanks_never_take_the_room_of_a_number() {
        for held in ["   ", "\u{7}", "\n\t"] {
            let mut number = Edit::with_capacity(4);
            number.take_numbers('.');
            number.set("12");
            number.select_all();
            clipboard::put(held);
            assert_eq!(
                number.key(Key::Letter('v'), COMMAND),
                Edited::Nothing,
                "{held:?}"
            );
            assert_eq!((number.text(), number.range()), ("12", (0, 2)), "{held:?}");
        }
        let mut number = Edit::with_capacity(4);
        number.take_numbers('.');
        clipboard::put("        \n2.5");
        assert_eq!(number.key(Key::Letter('v'), COMMAND), Edited::Changed);
        assert_eq!(number.text(), "2.5");
    }

    #[test]
    fn a_return_alone_breaks_a_line_of_a_text_of_several_and_a_pair_breaks_it_once() {
        clipboard::put("un\rdeux\r\ntrois");
        let mut lines = Edit::with_capacity(32).keeping_breaks();
        lines.key(Key::Letter('v'), COMMAND);
        assert_eq!(lines.text(), "un\ndeux\ntrois");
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
