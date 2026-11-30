//! A dialog over the editor: a veil over everything, a floating window in the middle with its
//! title, its message wrapped, a field for a prompt, its buttons at the bottom right (the default
//! one filled, in danger for an action that destroys). Enter plays the default, Escape cancels.

use super::empty::lines_of;
use super::{
    Button, ButtonKind, ButtonState, Event, FieldKind, FloatingWindow, Intent, Key, Look, Rect,
    TextField, WindowIntent,
};
use crate::canvas::Canvas;
use crate::text::{Style, Text};

/// What a dialog asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DialogKind {
    /// To confirm or cancel; in danger when the action destroys.
    Confirm {
        /// Whether the action destroys.
        danger: bool,
    },
    /// To read: one button.
    Alert,
    /// To type a line.
    Prompt,
}

/// What a dialog means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DialogIntent {
    /// Nothing to do.
    None,
    /// The default is played (for a prompt, read its text).
    Confirmed,
    /// It is cancelled.
    Cancelled,
}

/// The words of a dialog, from the table of labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DialogWords<'a> {
    /// Its title.
    pub(crate) title: &'a str,
    /// Its message.
    pub(crate) message: &'a str,
    /// The word of its default button.
    pub(crate) confirm: &'a str,
    /// The word of its button that cancels.
    pub(crate) cancel: &'a str,
}

/// The state of a dialog, kept by the caller while it is open.
#[derive(Clone, Debug)]
pub(crate) struct Dialog {
    /// What it asks.
    kind: DialogKind,
    /// Its window.
    window: FloatingWindow,
    /// Its buttons: the default, the one that cancels.
    buttons: [ButtonState; 2],
    /// The field of a prompt.
    field: TextField,
}

impl Dialog {
    /// A dialog of `kind` with `words`, in the middle of `bounds`, its field holding `capacity`
    /// bytes. Off the images.
    pub(crate) fn new(
        kind: DialogKind,
        (text, look): (&Text, &Look),
        bounds: Rect,
        (words, capacity): (&DialogWords<'_>, usize),
    ) -> Self {
        let width = look.dialog_width.min(bounds.w);
        let inner = width - 2 * look.dialog_padding;
        let lines = lines_of(text, Style::Body, words.message, inner).count();
        let lines = i64::try_from(lines).unwrap_or(0);
        let field = if kind == DialogKind::Prompt {
            look.control + look.gap
        } else {
            0
        };
        let height = look.title_bar
            + lines * text.line_height(Style::Body)
            + look.gap
            + field
            + look.control
            + 2 * look.dialog_padding;
        let rect = Rect::new(
            bounds.x + (bounds.w - width) / 2,
            bounds.y + (bounds.h - height) / 3,
            width,
            height,
        );
        let mut field = TextField::new(FieldKind::Text, "", capacity);
        if kind == DialogKind::Prompt {
            let inner = Self::field_rect(look, rect);
            field.start(inner, look, text, inner.x as f32);
        }
        Self {
            kind,
            window: FloatingWindow::new(rect),
            buttons: [ButtonState::default(); 2],
            field,
        }
    }

    /// The text typed in a prompt.
    pub(crate) fn typed(&self) -> &str {
        self.field.text()
    }

    /// The field of a prompt in the dialog at `rect`.
    fn field_rect(look: &Look, rect: Rect) -> Rect {
        let bottom = rect.bottom() - look.dialog_padding - look.control - look.gap;
        Rect::new(
            rect.x + look.dialog_padding,
            bottom - look.control,
            rect.w - 2 * look.dialog_padding,
            look.control,
        )
    }

    /// Its buttons, the default at the end, in the dialog at `rect`.
    fn button_rects(
        &self,
        (text, look): (&Text, &Look),
        rect: Rect,
        words: &DialogWords<'_>,
    ) -> [Rect; 2] {
        let y = rect.bottom() - look.dialog_padding - look.control;
        let confirm = Button::width(text, look, words.confirm);
        let confirm = Rect::new(
            rect.right() - look.dialog_padding - confirm,
            y,
            confirm,
            look.control,
        );
        let cancel = Button::width(text, look, words.cancel);
        let cancel = Rect::new(confirm.x - look.gap - cancel, y, cancel, look.control);
        [confirm, cancel]
    }

    /// Takes `event` within `bounds`; every event goes to it while it is open.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        bounds: Rect,
        words: &DialogWords<'_>,
    ) -> DialogIntent {
        match event {
            Event::Key(Key::Escape, _) => return DialogIntent::Cancelled,
            Event::Key(Key::Enter, _) => return DialogIntent::Confirmed,
            _ => {}
        }
        if self.window.event(event, look, bounds) == WindowIntent::Close {
            return DialogIntent::Cancelled;
        }
        let rect = self.window.rect();
        let [confirm, cancel] = self.button_rects((text, look), rect, words);
        if event.is_pointer() {
            if self.buttons[0].event(event, confirm) == Intent::Pressed {
                return DialogIntent::Confirmed;
            }
            if self.kind != DialogKind::Alert
                && self.buttons[1].event(event, cancel) == Intent::Pressed
            {
                return DialogIntent::Cancelled;
            }
        }
        if self.kind == DialogKind::Prompt {
            self.field
                .event(event, Self::field_rect(look, rect), look, text);
        }
        DialogIntent::None
    }

    /// Draws the veil over `bounds` and the dialog with `words`.
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        bounds: Rect,
        words: &DialogWords<'_>,
    ) {
        for y in bounds.y..bounds.bottom() {
            for x in bounds.x..bounds.right() {
                canvas.blend(x, y, look.veil, look.veil[3]);
            }
        }
        self.window.draw(canvas, text, look, words.title);
        let rect = self.window.rect();
        let inner = rect.w - 2 * look.dialog_padding;
        let mut y = rect.y + look.title_bar;
        for (start, end) in lines_of(text, Style::Body, words.message, inner) {
            text.draw(
                canvas,
                (rect.x + look.dialog_padding, y),
                Style::Body,
                look.text,
                &words.message[start..end],
            );
            y += text.line_height(Style::Body);
        }
        if self.kind == DialogKind::Prompt {
            self.field
                .draw(canvas, text, look, Self::field_rect(look, rect), "");
        }
        let [confirm, cancel] = self.button_rects((text, look), rect, words);
        let kind = match self.kind {
            DialogKind::Confirm { danger: true } => ButtonKind::Danger,
            _ => ButtonKind::Primary,
        };
        Button::draw(
            canvas,
            text,
            look,
            confirm,
            (words.confirm, kind),
            &self.buttons[0],
        );
        if self.kind != DialogKind::Alert {
            Button::draw(
                canvas,
                text,
                look,
                cancel,
                (words.cancel, ButtonKind::Neutral),
                &self.buttons[1],
            );
        }
    }
}
