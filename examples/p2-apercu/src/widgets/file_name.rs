//! The name of a file to create (a new document): its name muted above, then on one line the one
//! field of text, the whole width less its extension, and the extension in monospace, muted, a gap
//! after the field (the extension is never typed: the field holds the name alone).

use super::{Cursor, Event, FieldKind, Intent, Look, Rect, TextField};
use crate::canvas::Canvas;
use crate::text::{Cut, Style, Text};

/// Fixed (format): the style of an extension, digits and letters of one width.
const EXTENSION_STYLE: Style = Style::Value;

/// Where the parts of the name of a file lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileNameParts {
    /// The name of the field, above it.
    pub(crate) label: Rect,
    /// The field.
    pub(crate) field: Rect,
    /// The extension after the field (empty without one).
    pub(crate) extension: Rect,
}

/// The state of the name of a file, kept by the caller.
#[derive(Clone, Debug)]
pub(crate) struct FileNameField {
    /// The field of the name.
    pub(crate) field: TextField,
}

impl FileNameField {
    /// A field showing `name`, `capacity` bytes long at most. Off the images: it allocates the
    /// storage of its text.
    pub(crate) fn new(name: &str, capacity: usize) -> Self {
        Self {
            field: TextField::new(FieldKind::Text, name, capacity),
        }
    }

    /// The height of the whole: the line of its name, a gap, the field.
    pub(crate) fn height(text: &Text, look: &Look) -> i64 {
        text.line_height(look.form_style) + look.field_label_gap + look.control
    }

    /// The parts at `rect` with `extension` (empty for none) after the field.
    pub(crate) fn parts(text: &Text, look: &Look, rect: Rect, extension: &str) -> FileNameParts {
        let line = text.line_height(look.form_style);
        let label = Rect::new(rect.x, rect.y, rect.w, line);
        let y = label.bottom() + look.field_label_gap;
        let wide = if extension.is_empty() {
            0
        } else {
            text.width(EXTENSION_STYLE, extension).min(rect.w / 2)
        };
        let gap = if wide > 0 { look.gap } else { 0 };
        let field = Rect::new(rect.x, y, (rect.w - wide - gap).max(0), look.control);
        FileNameParts {
            label,
            field,
            extension: Rect::new(field.right() + gap, y, wide, look.control),
        }
    }

    /// Takes `event` for the whole at `rect`: what its field means.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
        extension: &str,
    ) -> Intent {
        let parts = Self::parts(text, look, rect, extension);
        self.field.set_style(look.form_style);
        self.field.event(event, parts.field, look, text)
    }

    /// What the pointer looks like over `point` of the whole at `rect`: the bar of text over its
    /// field, the arrow elsewhere.
    pub(crate) fn cursor(
        &self,
        (text, look): (&Text, &Look),
        rect: Rect,
        (extension, point): (&str, (f32, f32)),
    ) -> Cursor {
        if Self::parts(text, look, rect, extension)
            .field
            .contains(point)
        {
            self.field.cursor()
        } else {
            Cursor::Default
        }
    }

    /// Draws the whole at `rect`: `label` above, the field, `extension` after it.
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (label, extension): (&str, &str),
    ) {
        let parts = Self::parts(text, look, rect, extension);
        let style = look.form_style;
        text.draw_within(
            canvas,
            (parts.label.x, parts.label.y),
            style,
            look.muted,
            label,
            parts.label.w,
            Cut::End,
        );
        self.field.set_style(style);
        self.field.draw(canvas, text, look, parts.field, "");
        if !extension.is_empty() {
            let top = text.centred(EXTENSION_STYLE, parts.extension.y, parts.extension.h);
            text.draw_within(
                canvas,
                (parts.extension.x, top),
                EXTENSION_STYLE,
                look.faded(look.muted, self.field.disabled),
                extension,
                parts.extension.w,
                Cut::Start,
            );
        }
    }
}
