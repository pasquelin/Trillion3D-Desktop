//! A dialog over the editor: a veil over everything, a floating window centred across and a third
//! down, with its title, its message wrapped, a field for a prompt, its buttons at the bottom right
//! (the default one filled, in danger for an action that destroys). Enter plays the default,
//! Escape cancels.

use super::empty::{Align, draw_lines, lines_height};
use super::{
    Button, ButtonKind, ButtonState, Event, FieldKind, FloatingWindow, Intent, Key, Look, Rect,
    TextField, WindowButton, WindowHead, WindowIntent, paint,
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
    /// The head of its window of the system.
    head: WindowHead,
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
        let height = Self::height(kind, (text, look), words, width);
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
            head: WindowHead::DIALOG,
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

    /// The size of the window of a dialog of `kind` with `words`, at its width: its head, its
    /// message wrapped, its field, its buttons.
    pub(crate) fn size(
        kind: DialogKind,
        (text, look): (&Text, &Look),
        words: &DialogWords<'_>,
    ) -> (i64, i64) {
        let width = look.dialog_width;
        (width, Self::height(kind, (text, look), words, width))
    }

    /// The height of a dialog of `kind` with `words`, `width` wide.
    fn height(
        kind: DialogKind,
        (text, look): (&Text, &Look),
        words: &DialogWords<'_>,
        width: i64,
    ) -> i64 {
        let inner = width - 2 * look.dialog_padding;
        let message = lines_height(text, Style::Body, words.message, inner);
        let field = if kind == DialogKind::Prompt {
            look.control + look.gap
        } else {
            0
        };
        WindowHead::height(look)
            + message
            + look.gap
            + field
            + look.control
            + 2 * look.dialog_padding
    }

    /// A dialog of `kind` with `words`, the content of a window of the system of its own (its
    /// size [`Self::size`], the editor's head), its field holding `capacity` bytes. Off the images.
    pub(crate) fn in_window(
        kind: DialogKind,
        (text, look): (&Text, &Look),
        (words, capacity): (&DialogWords<'_>, usize),
    ) -> Self {
        let (width, height) = Self::size(kind, (text, look), words);
        Self::new(
            kind,
            (text, look),
            Rect::new(0, 0, width, height),
            (words, capacity),
        )
    }

    /// What Enter plays: the default, never the button that loses work (a confirmation that
    /// destroys cancels at Enter).
    fn on_enter(&self) -> DialogIntent {
        match self.kind {
            DialogKind::Confirm { danger: true } => DialogIntent::Cancelled,
            _ => DialogIntent::Confirmed,
        }
    }

    /// Takes `event`, in the pixels of its window (`size` large): Enter plays the default (never
    /// what loses work), Escape and the button that closes the window cancel; its window closed
    /// by the system is cancelled too. Every event of its window goes to it.
    pub(crate) fn event_window(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        words: &DialogWords<'_>,
        size: (i64, i64),
    ) -> DialogIntent {
        if self.head.event(event, look, size.0) == Some(WindowButton::Close) {
            return DialogIntent::Cancelled;
        }
        let rect = Rect::new(0, 0, size.0, size.1);
        self.play(event, (text, look), words, rect)
    }

    /// Draws it from (0, 0) of the canvas of its window, `size` large: the editor's head with
    /// its title, its message, its field, its buttons.
    pub(crate) fn draw_window(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        words: &DialogWords<'_>,
        size: (i64, i64),
    ) {
        canvas.fill(0, 0, size.0, size.1, look.chassis);
        self.head.draw(canvas, (text, look), size.0, words.title);
        self.draw_content(canvas, (text, look), words, Rect::new(0, 0, size.0, size.1));
    }

    /// Takes `event` within `bounds`; every event goes to it while it is open.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        bounds: Rect,
        words: &DialogWords<'_>,
    ) -> DialogIntent {
        // Drawn in the window, Enter confirms whatever the question: the form to retire.
        if matches!(event, Event::Key(Key::Enter, _)) {
            return DialogIntent::Confirmed;
        }
        if matches!(event, Event::Key(Key::Escape, _)) {
            return DialogIntent::Cancelled;
        }
        if self.window.event(event, look, bounds) == WindowIntent::Close {
            return DialogIntent::Cancelled;
        }
        self.play(event, (text, look), words, self.window.rect())
    }

    /// Takes `event` for the dialog at `rect`, its head the top of it.
    fn play(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        words: &DialogWords<'_>,
        rect: Rect,
    ) -> DialogIntent {
        match event {
            Event::Key(Key::Escape, _) => return DialogIntent::Cancelled,
            Event::Key(Key::Enter, _) => return self.on_enter(),
            _ => {}
        }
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
            let field = Self::field_rect(look, rect);
            // The one field of the dialog stays in its edit: a press away from it (on the
            // message, on a button let go elsewhere) does not end it.
            let takes = match event {
                Event::Down(point, _) | Event::Secondary(point, _) | Event::Wheel(point, _) => {
                    field.contains(point)
                }
                Event::FocusLost => false,
                _ => true,
            };
            if takes {
                self.field.event(event, field, look, text);
            }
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
        paint::veil(canvas, bounds, look.veil, look.veil[3]);
        self.window.draw(canvas, text, look, words.title);
        let rect = self.window.rect();
        self.draw_content(canvas, (text, look), words, rect);
    }

    /// Draws what the dialog at `rect` holds under its head: its message, its field, its buttons.
    fn draw_content(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        words: &DialogWords<'_>,
        rect: Rect,
    ) {
        let inner = rect.w - 2 * look.dialog_padding;
        let y = rect.y + look.title_bar;
        let at = ((rect.x + look.dialog_padding, y), inner);
        draw_lines(
            canvas,
            text,
            at,
            (Style::Body, look.text, Align::Start),
            words.message,
        );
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
