//! The field of a line of text, and the field of a search: a click edits it with the caret where
//! it was clicked, a drag selects, the keys move, select and remove, Command-A selects all,
//! Command-C copies, Command-X cuts, and a text given (typed or pasted) replaces the selection.
//! Enter, Tab or a press outside validate it; Escape puts back the text of before. A search
//! shows a lens and, while it holds text, a button that clears it; Escape clears it first.

use super::edit::Edit;
use super::{Cursor, Event, Intent, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::icons::{self, Icon};
use crate::text::{Cut, Style, Text};

/// The kind of a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldKind {
    /// A line of text.
    Text,
    /// A search: a lens before, a button that clears after.
    Search,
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
    /// Whether the pointer is over it, and over the button that clears.
    hover: (bool, bool),
    /// Its style of text, if not the style of a field.
    style: Option<Style>,
    /// Whether it cannot be played.
    pub(crate) disabled: bool,
}

impl TextField {
    /// The same, its text in `style`.
    pub(crate) fn styled(self, style: Style) -> Self {
        Self {
            style: Some(style),
            ..self
        }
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
            hover: (false, false),
            style: None,
            disabled: false,
        }
    }

    /// Its text.
    pub(crate) fn text(&self) -> &str {
        self.edit.text()
    }

    /// Replaces its text, unless it is being edited.
    pub(crate) fn set(&mut self, text: &str) {
        if !self.editing {
            self.edit.set(text);
        }
    }

    /// The text last copied or cut.
    pub(crate) fn clip(&self) -> &str {
        self.edit.clip()
    }

    /// Whether it is being edited.
    pub(crate) fn is_editing(&self) -> bool {
        self.editing
    }

    /// What the pointer looks like over it.
    pub(crate) fn cursor(&self) -> Cursor {
        match (self.disabled, self.hover.1) {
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
        if self.disabled {
            self.editing = false;
            self.selecting = false;
            return Intent::None;
        }
        let inner = self.inner(rect, look);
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
                self.hover = (
                    rect.contains(point),
                    clear.is_some_and(|button| button.contains(point)),
                );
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
                    self.editing = key == Key::Enter && self.kind == FieldKind::Search;
                    Intent::Submitted
                }
                Key::Escape => {
                    if self.kind == FieldKind::Search && !self.edit.text().is_empty() {
                        self.edit.set("");
                        return Intent::Edited;
                    }
                    self.editing = false;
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

    /// The room of its text.
    fn inner(&self, rect: Rect, look: &Look) -> Rect {
        let (lens, clear, padding) = match self.kind {
            FieldKind::Text => (0, 0, look.field_padding),
            FieldKind::Search => (
                look.glyph_row + look.gap / 2,
                look.glyph_small + look.gap / 2,
                look.field_padding,
            ),
            FieldKind::Bare => (0, 0, 0),
        };
        Rect::new(
            rect.x + padding + lens,
            rect.y,
            rect.w - 2 * padding - lens - clear,
            rect.h,
        )
    }

    /// The button that clears a search holding text.
    fn clear_button(&self, rect: Rect, look: &Look) -> Option<Rect> {
        (self.kind == FieldKind::Search && !self.edit.text().is_empty()).then(|| {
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
            paint::field_frame(canvas, look, rect, disabled, None);
        }
        let inner = self.inner(rect, look);
        let style = self.style(look);
        if self.kind == FieldKind::Search {
            let side = look.glyph_row;
            icons::draw(
                canvas,
                Icon::Search,
                rect.x + look.field_padding,
                rect.y + (rect.h - side) / 2,
                side,
                look.faded(look.muted, disabled),
            );
        }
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
                look.text,
                look.accent_soft,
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
        if let Some(button) = self.clear_button(rect, look) {
            let side = look.glyph_small;
            let color = if self.hover.1 { look.text } else { look.muted };
            icons::draw(
                canvas,
                Icon::Close,
                button.x + (button.w - side) / 2,
                button.y + (button.h - side) / 2,
                side,
                look.faded(color, disabled),
            );
        }
    }
}
