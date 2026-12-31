//! The field of a line of text, and the field of a search: a click edits it with the caret where
//! it was clicked, a drag selects, the keys move, select and remove, Command-A selects all,
//! Command-C copies and Command-X cuts to the system's clipboard, and a text given (typed, or
//! pasted by Command-V) replaces the selection.
//! Enter, Tab or a press outside validate it; Escape puts back the text of before. A search
//! shows a lens and, while it holds text, a button that clears it; Escape clears it first. A field
//! of several lines wraps its text at its words, Enter breaking a line.

use super::edit::Edit;
use super::{Cursor, Event, Intent, Key, Look, Mods, Rect, paint, tab_way};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::numbers::{HALVES, TWICE};
use crate::text::{Cut, Style, Text};

/// The kind of a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    /// A line of text.
    Text,
    /// A search: a lens before, a button that clears after.
    Search,
    /// The search of the column of a window that is not a panel (the settings): no lens, its
    /// words where those of a field start; it clears as a search does.
    WindowSearch,
    /// A line of text without a frame nor a margin, inside another control (the value of a
    /// color, the name of a row being renamed).
    Bare,
    /// Several lines one types (a prompt), as the web editor's `TextArea`: wrapped at its words
    /// within its frame, Enter breaks a line, the arrows up and down move from line to line; the
    /// lines past its height scroll to keep the caret in view.
    Lines,
}

/// What is seen of a field besides its text ([`TextField::face`]): whether edited, whether a
/// selection is dragged, the pointer over its button, its caret and selection.
pub type FieldFace = (bool, bool, bool, (usize, usize, usize));

/// The state of a field of text, kept by the caller.
#[derive(Clone, Debug)]
pub struct TextField {
    /// Its kind.
    kind: FieldKind,
    /// Its text and its caret.
    edit: Edit,
    /// Whether it is edited (it has the focus).
    editing: bool,
    /// Whether a press selects.
    selecting: bool,
    /// Whether the pointer is over the button that clears.
    over_clear: bool,
    /// Its style of text, if not the style of a field.
    style: Option<Style>,
    /// Of several lines: the first line shown.
    top_line: usize,
    /// Whether it cannot be played.
    pub disabled: bool,
}

/// Whether `key` held with `mods` validates a field being edited: Enter, or Tab that walks
/// ([`tab_way`]).
const fn validates(key: Key, mods: Mods) -> bool {
    matches!(key, Key::Enter) || tab_way(key, mods).is_some()
}

/// The lines of `words` as a field of several lines shows them within `width` in `style`: each
/// paragraph (a line break ends one) wrapped at its words, an empty one a line of its own; each
/// line its start and end in bytes. No allocation.
fn shown_lines<'w>(
    text: &'w Text,
    style: Style,
    words: &'w str,
    width: i64,
) -> impl Iterator<Item = (usize, usize)> + 'w {
    words
        .split('\n')
        .scan(0, |offset, paragraph| {
            let start = *offset;
            *offset += paragraph.len() + 1;
            Some((start, paragraph))
        })
        .flat_map(move |(start, paragraph)| {
            let mut wrapped = super::empty::lines_of(text, style, paragraph, width).peekable();
            let end = start + paragraph.len();
            let blank = wrapped.peek().is_none().then_some((end, end));
            wrapped
                .map(move |(from, to)| (start + from, start + to))
                .chain(blank)
        })
}

/// The line of `lines` the byte `at` lies on (the last that starts at it or before): its index
/// and its start and end.
fn line_holding(lines: impl Iterator<Item = (usize, usize)>, at: usize) -> (usize, (usize, usize)) {
    lines
        .enumerate()
        .take_while(|(index, (start, _))| *index == 0 || *start <= at)
        .last()
        .unwrap_or((0, (0, 0)))
}

impl TextField {
    /// The same, its text in `style`.
    pub fn styled(self, style: Style) -> Self {
        Self {
            style: Some(style),
            ..self
        }
    }

    /// Sets its style of text (a field inside another control follows that control's look).
    pub fn set_style(&mut self, style: Style) {
        self.style = Some(style);
    }

    /// Takes only what a number holds, its decimal sign `sign` (`Edit::take_numbers`).
    pub fn take_numbers(&mut self, sign: char) {
        self.edit.take_numbers(sign);
    }

    /// Its style of text.
    fn style(&self, look: &Look) -> Style {
        self.style.unwrap_or(look.field_style)
    }

    /// A field of `kind` holding `text`, up to `capacity` bytes. Off the images: it allocates the
    /// storage of its text.
    pub fn new(kind: FieldKind, text: &str, capacity: usize) -> Self {
        let mut edit = Edit::with_capacity(capacity);
        if kind == FieldKind::Lines {
            edit = edit.keeping_breaks();
        }
        edit.set(text);
        Self {
            kind,
            edit,
            editing: false,
            selecting: false,
            over_clear: false,
            style: None,
            top_line: 0,
            disabled: false,
        }
    }

    /// The space between the frame of a field of several lines and its lines, above and under
    /// them: its edge and half a gap, as the web editor's text area (`py-1`).
    pub fn lines_rise(look: &Look) -> i64 {
        look.edge + look.gap / HALVES
    }

    /// The byte under `point` of the text in `inner`: of several lines, on the line under it.
    fn hit_at(&self, text: &Text, look: &Look, inner: Rect, point: (f32, f32)) -> usize {
        let style = self.style(look);
        if self.kind != FieldKind::Lines {
            return self.edit.hit(text, style, inner.x, point.0);
        }
        let words = self.edit.text();
        let line = text.line_height(style).max(1) as f32;
        let row = ((point.1 - inner.y as f32) / line).floor().max(0.0) as usize + self.top_line;
        let (start, end) = shown_lines(text, style, words, inner.w)
            .take(row.saturating_add(1))
            .last()
            .unwrap_or((0, 0));
        start + text.nearest(style, &words[start..end], point.0 - inner.x as f32)
    }

    /// Moves the caret of a field of several lines to the line above (or under, `down`) at the
    /// same place across, the selection grown with `extend`; past the first line its start, past
    /// the last its end.
    fn step_line(
        &mut self,
        (text, look): (&Text, &Look),
        width: i64,
        (down, extend): (bool, bool),
    ) {
        let style = self.style(look);
        let words = self.edit.text();
        let (caret, _) = self.edit.caret_and_range();
        let (index, (start, _)) = line_holding(shown_lines(text, style, words, width), caret);
        let across = text.width(style, &words[start..caret]) as f32;
        let target = if down {
            Some(index + 1)
        } else {
            index.checked_sub(1)
        };
        let to = match target.and_then(|at| shown_lines(text, style, words, width).nth(at)) {
            Some((start, end)) => start + text.nearest(style, &words[start..end], across),
            None if down => words.len(),
            None => 0,
        };
        self.edit.place(to, extend);
    }

    /// Its text.
    pub fn text(&self) -> &str {
        self.edit.text()
    }

    /// Whether it is a search: Escape and its button clear it, Enter keeps it edited.
    fn searches(&self) -> bool {
        matches!(self.kind, FieldKind::Search | FieldKind::WindowSearch)
    }

    /// Replaces its text, unless it is being edited.
    pub fn set(&mut self, text: &str) {
        if !self.editing {
            self.edit.set(text);
        }
    }

    /// Shows `text` whole, however long, unless it is being edited: its storage grows to hold it.
    /// For a value written back with others: one cut short would be lost as another is changed.
    pub fn set_whole(&mut self, text: &str) {
        if !self.editing {
            self.edit.make_room_for(text);
            self.edit.set(text);
        }
    }

    /// Gives up its edit, if one is under way: its text of before the edit comes back, none of it
    /// kept. Whether one was.
    pub fn give_up(&mut self) -> bool {
        self.selecting = false;
        let editing = std::mem::take(&mut self.editing);
        if editing {
            self.edit.revert();
        }
        editing
    }

    /// Whether it is being edited.
    pub fn is_editing(&self) -> bool {
        self.editing
    }

    /// Whether its text is not the one of when its last edit began: an edit validated as it
    /// began changed nothing.
    pub fn changed(&self) -> bool {
        self.edit.changed()
    }

    /// Whether Enter breaks a line in it now: of several lines, and edited. The edit then goes
    /// on after Enter, where any other field ends it.
    pub fn breaks_lines(&self) -> bool {
        self.editing && self.kind == FieldKind::Lines
    }

    /// What is seen of it besides its text (whether edited, its caret and selection, the pointer
    /// over its button): two equal faces draw the same, for a control that says when it changed.
    pub fn face(&self) -> FieldFace {
        (
            self.editing,
            self.selecting,
            self.over_clear,
            self.edit.marks(),
        )
    }

    /// What the pointer looks like over it.
    pub fn cursor(&self) -> Cursor {
        match (self.disabled, self.over_clear) {
            (true, _) => Cursor::NotAllowed,
            (false, true) => Cursor::Pointer,
            (false, false) => Cursor::Text,
        }
    }

    /// Takes `event` for the field at `rect`; gives what the user meant.
    pub fn event(&mut self, event: Event<'_>, rect: Rect, look: &Look, text: &Text) -> Intent {
        let inner = self.inner(rect, look);
        self.event_in(event, (rect, inner), look, text)
    }

    /// Takes `event` for a field whose whole is `outer` and whose text lies in `inner` (a field
    /// drawn inside another control: the value of a number, of a color, a name renamed).
    pub fn event_in(
        &mut self,
        event: Event<'_>,
        (rect, inner): (Rect, Rect),
        look: &Look,
        text: &Text,
    ) -> Intent {
        if self.disabled {
            // Greyed while it was edited: the edit is undone, never left open.
            return if self.give_up() {
                Intent::Reverted
            } else {
                Intent::None
            };
        }
        let clear = self.clear_button(rect, look);
        match event {
            Event::Down(point, mods) => {
                if !rect.contains(point) {
                    self.selecting = false;
                    return if self.editing {
                        self.editing = false;
                        Intent::Submitted
                    } else {
                        Intent::None
                    };
                }
                if clear.is_some_and(|button| button.contains(point)) {
                    self.edit.set("");
                    // Emptied, the field has no × any more: the pointer is over its text.
                    self.over_clear = false;
                    return Intent::Edited;
                }
                if !self.editing {
                    self.editing = true;
                    self.edit.begin();
                }
                let at = self.hit_at(text, look, inner, point);
                self.edit.place(at, mods.shift);
                self.selecting = true;
                Intent::None
            }
            Event::Move(point, _) => {
                self.over_clear = clear.is_some_and(|button| button.contains(point));
                if self.selecting {
                    let at = self.hit_at(text, look, inner, point);
                    self.edit.place(at, true);
                }
                Intent::None
            }
            Event::Up(..) => {
                self.selecting = false;
                Intent::None
            }
            // Of several lines, Enter breaks the line and the arrows up and down move between
            // them.
            Event::Key(Key::Enter, _) if self.editing && self.kind == FieldKind::Lines => {
                if self.edit.insert("\n") {
                    Intent::Edited
                } else {
                    Intent::None
                }
            }
            Event::Key(key @ (Key::Up | Key::Down), mods)
                if self.editing && self.kind == FieldKind::Lines =>
            {
                self.step_line((text, look), inner.w, (key == Key::Down, mods.shift));
                Intent::None
            }
            Event::Key(key, mods) if self.editing => match key {
                // Tab with Command, Control or Option walks nowhere: the field keeps the keys.
                _ if validates(key, mods) => {
                    self.editing = key == Key::Enter && self.searches();
                    if self.editing {
                        // A search validated stays edited: what Escape puts back is what it holds
                        // now.
                        self.edit.keep();
                    }
                    Intent::Submitted
                }
                Key::Escape => {
                    self.editing = false;
                    if self.searches() {
                        // Escape empties a search, then leaves it empty: an old search never
                        // comes back.
                        if self.edit.text().is_empty() {
                            self.edit.keep();
                            return Intent::Reverted;
                        }
                        self.editing = true;
                        self.edit.set("");
                        return Intent::Edited;
                    }
                    self.edit.revert();
                    Intent::Reverted
                }
                _ => self.edit.key(key, mods).intent(),
            },
            Event::Text(typed) if self.editing => {
                if self.edit.insert(typed) {
                    Intent::Edited
                } else {
                    Intent::None
                }
            }
            Event::FocusLost if self.editing => {
                self.editing = false;
                self.selecting = false;
                Intent::Submitted
            }
            _ => Intent::None,
        }
    }

    /// Begins editing with the caret under `x` in the text lying in `inner` (a control that
    /// edits on a click of its own, such as the field of a number).
    pub fn start(&mut self, inner: Rect, look: &Look, text: &Text, x: f32) {
        self.editing = true;
        self.edit.begin();
        let at = self.hit_at(text, look, inner, (x, inner.y as f32));
        self.edit.place(at, false);
    }

    /// Begins editing with all of its text selected (a control reached by Tab), what Escape puts
    /// back being that text.
    pub fn start_selected(&mut self) {
        self.editing = true;
        self.edit.begin();
        self.edit.select_all();
    }

    /// Its window got the focus back (an alert closed, the application came back in front): if
    /// it held the keys, it keeps them with all its text selected, so that typing at once
    /// replaces it all (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, 18.15). A field not edited stays so.
    pub fn focus_back(&mut self) {
        if self.editing {
            self.selecting = false;
            self.edit.select_all();
        }
    }

    /// Replaces its text while it is edited, all of it selected (a value stepped by a key).
    pub fn replace(&mut self, text: &str) {
        self.edit.set(text);
        self.edit.select_all();
    }

    /// The room of its text.
    fn inner(&self, rect: Rect, look: &Look) -> Rect {
        let (lens, clear, padding) = match self.kind {
            FieldKind::Text => (0, 0, look.input_padding),
            // The lens lies at the padding: the words start at the inset.
            FieldKind::Search => (
                look.search_inset - look.field_padding,
                look.glyph_small + look.gap / HALVES,
                look.field_padding,
            ),
            FieldKind::WindowSearch => {
                (0, look.glyph_small + look.gap / HALVES, look.input_padding)
            }
            FieldKind::Bare => (0, 0, 0),
            FieldKind::Lines => (0, 0, look.input_padding),
        };
        // Of several lines, the lines from the top under a rise; a line, centred in its height.
        let rise = if self.kind == FieldKind::Lines {
            Self::lines_rise(look)
        } else {
            0
        };
        Rect::new(
            rect.x + padding + lens,
            rect.y + rise,
            rect.w - TWICE * padding - lens - clear,
            rect.h - TWICE * rise,
        )
    }

    /// Whether `point` is on the button that clears the search at `rect` (none while it is
    /// empty).
    pub fn over_clear_at(&self, rect: Rect, look: &Look, point: (f32, f32)) -> bool {
        self.clear_button(rect, look)
            .is_some_and(|button| button.contains(point))
    }

    /// The button that clears a search holding text.
    fn clear_button(&self, rect: Rect, look: &Look) -> Option<Rect> {
        (self.searches() && !self.edit.text().is_empty()).then(|| {
            let side = look.glyph_row;
            Rect::new(
                rect.right() - look.field_padding / HALVES - side,
                rect.centred_y(side),
                side,
                side,
            )
        })
    }

    /// Draws the field at `rect`, `placeholder` shown muted while it is empty.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        placeholder: &str,
    ) {
        let disabled = self.disabled;
        if self.kind != FieldKind::Bare {
            // Being edited, the color of text. A refusal is said by a line under the field, never
            // by its edge.
            let edge = self.editing.then_some(look.text);
            paint::field_frame(canvas, look, rect, disabled, edge);
        }
        let inner = self.inner(rect, look);
        if self.kind == FieldKind::Search {
            let side = look.glyph_row;
            text.icon(
                canvas,
                Icon::Search,
                rect.x + look.field_padding,
                rect.centred_y(side),
                side,
                look.faded(look.muted, disabled),
            );
        }
        self.draw_text(canvas, text, look, inner, placeholder);
        if let Some(button) = self.clear_button(rect, look) {
            let side = look.glyph_small;
            let color = if self.over_clear {
                look.text
            } else {
                look.muted
            };
            text.icon(
                canvas,
                Icon::Close,
                button.centred_x(side),
                button.centred_y(side),
                side,
                look.faded(color, disabled),
            );
        }
    }

    /// Draws the text of a field of several lines in `inner`, from its first line shown (moved to
    /// keep the caret in view while it is edited) as many as its height holds: the placeholder
    /// while it is empty, the selection and the caret while it is edited.
    fn draw_lines(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        inner: Rect,
        placeholder: &str,
    ) {
        let style = self.style(look);
        let line = text.line_height(style).max(1);
        let rows = usize::try_from(inner.h / line).unwrap_or(0).max(1);
        let words = self.edit.text();
        let (caret, (from, to)) = self.edit.caret_and_range();
        // The line of the caret, only while edited: a field at rest lays its lines once.
        let caret_line = self
            .editing
            .then(|| line_holding(shown_lines(text, style, words, inner.w), caret).0);
        if let Some(caret_line) = caret_line {
            self.top_line = self
                .top_line
                .clamp((caret_line + 1).saturating_sub(rows), caret_line);
        }
        let ink = look.faded(look.text, self.disabled);
        if words.is_empty() && !placeholder.is_empty() {
            let muted = look.faded(look.muted, self.disabled);
            let at = (inner.x, inner.y);
            text.draw_within(canvas, at, style, muted, placeholder, inner.w, Cut::End);
        }
        let shown = shown_lines(text, style, words, inner.w)
            .enumerate()
            .skip(self.top_line)
            .take(rows);
        for (row, (index, (start, end))) in (0_i64..).zip(shown) {
            let top = inner.y + row * line;
            let x_of = |at: usize| inner.x + text.width(style, &words[start..at.clamp(start, end)]);
            if self.editing && from.clamp(start, end) < to.clamp(start, end) {
                let (left, right) = (x_of(from), x_of(to));
                canvas.fill(left, top, right - left, line, look.accent_soft);
            }
            text.draw(canvas, (inner.x, top), style, ink, &words[start..end]);
            if caret_line == Some(index) {
                let x = inner.x + text.width(style, &words[start..caret.max(start)]);
                canvas.fill(x, top, look.edge, line, look.text);
            }
        }
    }

    /// Draws its text in `inner`: the placeholder while it is empty, the caret and the selection
    /// while it is edited, the text cut with an ellipsis otherwise.
    pub fn draw_text(
        &mut self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        inner: Rect,
        placeholder: &str,
    ) {
        if self.kind == FieldKind::Lines {
            self.draw_lines(canvas, (text, look), inner, placeholder);
            return;
        }
        let disabled = self.disabled;
        let style = self.style(look);
        if self.edit.text().is_empty() && !placeholder.is_empty() {
            let top = text.centred(style, inner.y, inner.h);
            text.draw_within(
                canvas,
                (inner.x, top),
                style,
                look.faded(look.muted, disabled),
                placeholder,
                inner.w,
                Cut::End,
            );
        }
        if self.editing {
            self.edit.draw(
                canvas,
                text,
                style,
                inner,
                (look.text, look.accent_soft),
                Some(look.edge),
            );
        } else if !self.edit.text().is_empty() {
            let top = text.centred(style, inner.y, inner.h);
            text.draw_within(
                canvas,
                (inner.x, top),
                style,
                look.faded(look.text, disabled),
                self.edit.text(),
                inner.w,
                Cut::End,
            );
        }
    }
}
