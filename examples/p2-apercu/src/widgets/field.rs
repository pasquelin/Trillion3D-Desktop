//! The field of a line of text, and the field of a search: a click edits it with the caret where
//! it was clicked, a drag selects, the keys move, select and remove, Command-A selects all,
//! Command-C copies, Command-X cuts, and a text given (typed or pasted) replaces the selection.
//! Enter, Tab or a press outside validate it; Escape puts back the text of before. A search
//! shows a lens and, while it holds text, a button that clears it; Escape clears it first.

use super::edit::Edit;
use super::{Cursor, Event, Intent, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::text::{Cut, Style, Text};

/// The kind of a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldKind {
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
}

/// The state of a field of text, kept by the caller.
#[derive(Clone, Debug)]
pub(crate) struct TextField {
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
    /// Whether it cannot be played.
    pub(crate) disabled: bool,
    /// Whether what it holds is refused (a field required left empty): its edge in the color of
    /// danger, once the person has typed in it.
    pub(crate) alert: bool,
    /// Whether the person has typed in it: a field never touched shows no refusal, focused or
    /// not.
    touched: bool,
}

impl TextField {
    /// The same, its text in `style`.
    pub(crate) fn styled(self, style: Style) -> Self {
        Self {
            style: Some(style),
            ..self
        }
    }

    /// Sets its style of text (a field inside another control follows that control's look).
    pub(crate) fn set_style(&mut self, style: Style) {
        self.style = Some(style);
    }

    /// Its style of text.
    fn style(&self, look: &Look) -> Style {
        self.style.unwrap_or(look.field_style)
    }

    /// A field of `kind` holding `text`, up to `capacity` bytes. Off the images: it allocates the
    /// storage of its text.
    pub(crate) fn new(kind: FieldKind, text: &str, capacity: usize) -> Self {
        let mut edit = Edit::with_capacity(capacity);
        edit.set(text);
        Self {
            kind,
            edit,
            editing: false,
            selecting: false,
            over_clear: false,
            style: None,
            disabled: false,
            alert: false,
            touched: false,
        }
    }

    /// Its text.
    pub(crate) fn text(&self) -> &str {
        self.edit.text()
    }

    /// Whether it is a search: Escape and its button clear it, Enter keeps it edited.
    fn searches(&self) -> bool {
        matches!(self.kind, FieldKind::Search | FieldKind::WindowSearch)
    }

    /// Replaces its text, unless it is being edited.
    pub(crate) fn set(&mut self, text: &str) {
        if !self.editing {
            self.edit.set(text);
        }
    }

    /// The text last copied or cut: the tests read it (no host puts it on a clipboard yet).
    #[cfg(test)]
    pub(crate) fn clip(&self) -> &str {
        self.edit.clip()
    }

    /// Whether it is being edited.
    pub(crate) fn is_editing(&self) -> bool {
        self.editing
    }

    /// What is seen of it besides its text (whether edited, its caret and selection, the pointer
    /// over its button): two equal faces draw the same, for a control that says when it changed.
    pub(super) fn face(&self) -> (bool, bool, bool, (usize, usize, usize)) {
        (
            self.editing,
            self.selecting,
            self.over_clear,
            self.edit.marks(),
        )
    }

    /// What the pointer looks like over it.
    pub(crate) fn cursor(&self) -> Cursor {
        match (self.disabled, self.over_clear) {
            (true, _) => Cursor::NotAllowed,
            (false, true) => Cursor::Pointer,
            (false, false) => Cursor::Text,
        }
    }

    /// Takes `event` for the field at `rect`; gives what the user meant.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        look: &Look,
        text: &Text,
    ) -> Intent {
        let inner = self.inner(rect, look);
        let intent = self.event_in(event, (rect, inner), look, text);
        // Once the person has typed in it, what it holds may be refused.
        self.touched |= intent == Intent::Edited;
        intent
    }

    /// Takes `event` for a field whose whole is `outer` and whose text lies in `inner` (a field
    /// drawn inside another control: the value of a number, of a color, a name renamed).
    pub(crate) fn event_in(
        &mut self,
        event: Event<'_>,
        (rect, inner): (Rect, Rect),
        look: &Look,
        text: &Text,
    ) -> Intent {
        if self.disabled {
            self.selecting = false;
            // Greyed while it was edited: the edit is undone, never left open.
            if std::mem::take(&mut self.editing) {
                self.edit.revert();
                return Intent::Reverted;
            }
            return Intent::None;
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
                    return Intent::Edited;
                }
                if !self.editing {
                    self.editing = true;
                    self.edit.begin();
                }
                let at = self.edit.hit(text, self.style(look), inner.x, point.0);
                self.edit.place(at, mods.shift);
                self.selecting = true;
                Intent::None
            }
            Event::Move(point, _) => {
                self.over_clear = clear.is_some_and(|button| button.contains(point));
                if self.selecting {
                    let at = self.edit.hit(text, self.style(look), inner.x, point.0);
                    self.edit.place(at, true);
                }
                Intent::None
            }
            Event::Up(..) => {
                self.selecting = false;
                Intent::None
            }
            Event::Key(key, mods) if self.editing => match key {
                Key::Enter | Key::Tab => {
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
    pub(crate) fn start(&mut self, inner: Rect, look: &Look, text: &Text, x: f32) {
        self.editing = true;
        self.edit.begin();
        let at = self.edit.hit(text, self.style(look), inner.x, x);
        self.edit.place(at, false);
    }

    /// Begins editing with all of its text selected (a control reached by Tab), what Escape puts
    /// back being that text.
    pub(crate) fn start_selected(&mut self) {
        self.editing = true;
        self.edit.begin();
        self.edit.select_all();
    }

    /// Its window got the focus back (an alert closed, the application came back in front): if
    /// it held the keys, it keeps them with all its text selected, so that typing at once
    /// replaces it all (`docs/specs/editeur.md`, 18.15). A field not edited stays so.
    pub(crate) fn focus_back(&mut self) {
        if self.editing {
            self.selecting = false;
            self.edit.select_all();
        }
    }

    /// Replaces its text while it is edited, all of it selected (a value stepped by a key).
    pub(crate) fn replace(&mut self, text: &str) {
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
                look.glyph_small + look.gap / 2,
                look.field_padding,
            ),
            FieldKind::WindowSearch => (0, look.glyph_small + look.gap / 2, look.input_padding),
            FieldKind::Bare => (0, 0, 0),
        };
        Rect::new(
            rect.x + padding + lens,
            rect.y,
            rect.w - 2 * padding - lens - clear,
            rect.h,
        )
    }

    /// Whether `point` is on the button that clears the search at `rect` (none while it is
    /// empty).
    pub(crate) fn over_clear_at(&self, rect: Rect, look: &Look, point: (f32, f32)) -> bool {
        self.clear_button(rect, look)
            .is_some_and(|button| button.contains(point))
    }

    /// The button that clears a search holding text.
    fn clear_button(&self, rect: Rect, look: &Look) -> Option<Rect> {
        (self.searches() && !self.edit.text().is_empty()).then(|| {
            let side = look.glyph_row;
            Rect::new(
                rect.right() - look.field_padding / 2 - side,
                rect.y + (rect.h - side) / 2,
                side,
                side,
            )
        })
    }

    /// Draws the field at `rect`, `placeholder` shown muted while it is empty.
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        placeholder: &str,
    ) {
        let disabled = self.disabled;
        if self.kind != FieldKind::Bare {
            // Refused, the edge of danger; being edited, the color of text.
            let edge = (self.alert && self.touched)
                .then_some(look.danger)
                .or(self.editing.then_some(look.text));
            paint::field_frame(canvas, look, rect, disabled, edge);
        }
        let inner = self.inner(rect, look);
        if self.kind == FieldKind::Search {
            let side = look.glyph_row;
            text.icon(
                canvas,
                Icon::Search,
                rect.x + look.field_padding,
                rect.y + (rect.h - side) / 2,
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
                button.x + (button.w - side) / 2,
                button.y + (button.h - side) / 2,
                side,
                look.faded(color, disabled),
            );
        }
    }

    /// Draws its text in `inner`: the placeholder while it is empty, the caret and the selection
    /// while it is edited, the text cut with an ellipsis otherwise.
    pub(crate) fn draw_text(
        &mut self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        inner: Rect,
        placeholder: &str,
    ) {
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
