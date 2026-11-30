//! A dialog of the editor (a question to confirm or cancel), a window of the system of its own
//! (DEC-275): the editor's head (`window_head`) with its title, the system's buttons of the window
//! in it; under it the message, wrapped as a legend; at the bottom right the button that cancels
//! and the default one (in danger when the action destroys). Enter plays the default, Escape
//! cancels. One writing for every dialog: [`DialogWindow::open`] with its words, over the window
//! that asks. While it is open, it alone takes the input (`docs/specs/editeur.md` §17.3).
//!
//! It is made of the components (a button, a legend): what it lays out is the window around them.
//! Who asked hears the answer: the window of settings, or the window of the modules.

use t3dd_metal_bridge::MainThreadMarker;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use crate::panes::{Pane, PaneKind, Place};
use crate::presenter::Gpu;
use crate::text::Text;
use crate::widgets::{
    self, Button, ButtonKind, ButtonState, DialogIntent, DialogWords, Event, Intent, Key, Look,
    Rect,
};
use crate::window_head;

/// A question: its title and its message (written when it is asked, names in them), the words
/// of its two buttons, whether its default destroys.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Question {
    pub(crate) title: String,
    pub(crate) message: String,
    pub(crate) confirm: &'static str,
    pub(crate) cancel: &'static str,
    pub(crate) danger: bool,
}

impl Question {
    /// The question of `words`, its default destroying if `danger`.
    pub(crate) fn of(words: DialogWords<'static>, danger: bool) -> Self {
        Self {
            title: words.title.to_owned(),
            message: words.message.to_owned(),
            confirm: words.confirm,
            cancel: words.cancel,
            danger,
        }
    }

    /// Its words, as the components read them.
    fn words(&self) -> DialogWords<'_> {
        DialogWords {
            title: &self.title,
            message: &self.message,
            confirm: self.confirm,
            cancel: self.cancel,
        }
    }
}

/// A dialog open in its window.
#[derive(Debug)]
pub(crate) struct DialogWindow {
    pub(crate) pane: Pane,
    question: Question,
    /// The default, the one that cancels.
    buttons: [ButtonState; 2],
}

impl DialogWindow {
    /// Opens the dialog of `words` centred over `over`, at the density of `look`. Off the
    /// images: it makes a window and its surface.
    pub(crate) fn open(
        (event_loop, gpu): (&ActiveEventLoop, &mut Gpu),
        (over, main): (&Window, MainThreadMarker),
        (text, look): (&Text, &Look),
        question: Question,
    ) -> Result<Self, String> {
        let (width, height) = Self::size(text, look, &question.words());
        let scale = over.scale_factor();
        let kind = PaneKind::Dialog { title: "" };
        let size = (width as f64 / scale, height as f64 / scale);
        let pane = Pane::open((event_loop, gpu), kind, Place::Centred(over), size, main)?;
        pane.window.set_title(&question.title);
        Ok(Self {
            pane,
            question,
            buttons: [ButtonState::default(); 2],
        })
    }

    /// Its size in pixels: the width of a dialog of the style, the height of its head, its
    /// message and its buttons.
    fn size(text: &Text, look: &Look, words: &DialogWords<'_>) -> (i64, i64) {
        let width = look.dialog_width;
        let inner = width - 2 * look.dialog_padding;
        let message = widgets::legend_height(text, look, inner, words.message);
        let height = window_head::height(look.scale)
            + message
            + look.gap
            + look.control
            + 2 * look.dialog_padding;
        (width, height)
    }

    /// Its buttons in its window `bounds`: the default at the end, the one that cancels before
    /// it.
    fn button_rects(&self, (text, look): (&Text, &Look), bounds: Rect) -> [Rect; 2] {
        let y = bounds.bottom() - look.dialog_padding - look.control;
        let confirm = Button::width(text, look, self.question.confirm);
        let confirm = Rect::new(
            bounds.right() - look.dialog_padding - confirm,
            y,
            confirm,
            look.control,
        );
        let cancel = Button::width(text, look, self.question.cancel);
        let cancel = Rect::new(confirm.x - look.gap - cancel, y, cancel, look.control);
        [confirm, cancel]
    }

    /// Takes `event`, in the pixels of its window: what was answered.
    pub(crate) fn event(&mut self, event: Event<'_>, (text, look): (&Text, &Look)) -> DialogIntent {
        self.pane.stale = true;
        match event {
            Event::Key(Key::Enter, _) => return DialogIntent::Confirmed,
            Event::Key(Key::Escape, _) => return DialogIntent::Cancelled,
            _ => {}
        }
        if !event.is_pointer() {
            return DialogIntent::None;
        }
        let rects = self.button_rects((text, look), self.pane.bounds());
        for (index, (state, rect)) in self.buttons.iter_mut().zip(rects).enumerate() {
            if state.event(event, rect) == Intent::Pressed {
                return if index == 0 {
                    DialogIntent::Confirmed
                } else {
                    DialogIntent::Cancelled
                };
            }
        }
        DialogIntent::None
    }

    /// The middle of its button `index` (0 the default, 1 the one that cancels), in the pixels
    /// of its window: where the self-test presses it.
    pub(crate) fn button_middle(&self, (text, look): (&Text, &Look), index: usize) -> (f32, f32) {
        let rect = self.button_rects((text, look), self.pane.bounds())[index.min(1)];
        ((rect.x + rect.w / 2) as f32, (rect.y + rect.h / 2) as f32)
    }

    /// Draws it into its window and presents it, when it changed.
    pub(crate) fn draw(
        &mut self,
        gpu: &mut Gpu,
        (text, look): (&Text, &Look),
        main: MainThreadMarker,
    ) -> Result<(), String> {
        self.pane.begin(gpu, main)?;
        let bounds = self.pane.bounds();
        let [confirm, cancel] = self.button_rects((text, look), bounds);
        let canvas = &mut self.pane.canvas;
        canvas.fill(bounds.x, bounds.y, bounds.w, bounds.h, look.chassis);
        let head = Rect::new(
            bounds.x,
            bounds.y,
            bounds.w,
            window_head::height(look.scale),
        );
        window_head::draw(
            canvas,
            text,
            (head, look.scale),
            (look.chassis, look.text),
            (&self.question.title, bounds.w),
        );
        widgets::draw_legend(
            canvas,
            text,
            look,
            (
                (bounds.x + look.dialog_padding, head.bottom()),
                bounds.w - 2 * look.dialog_padding,
            ),
            &self.question.message,
        );
        let kind = if self.question.danger {
            ButtonKind::Danger
        } else {
            ButtonKind::Primary
        };
        Button::draw(
            canvas,
            text,
            look,
            confirm,
            (self.question.confirm, kind),
            &self.buttons[0],
        );
        Button::draw(
            canvas,
            text,
            look,
            cancel,
            (self.question.cancel, ButtonKind::Neutral),
            &self.buttons[1],
        );
        self.pane.present(gpu)
    }
}
