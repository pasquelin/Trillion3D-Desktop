//! The host of a dialog of the editor (a question to confirm or cancel): a window of the system of
//! its own, over the window that asks; what it holds (the editor's head with its title, the
//! message, the buttons; Enter plays the default but never what loses work, Escape cancels) is the
//! component of a dialog, drawn into it. One writing for every dialog: [`DialogWindow::open`] with
//! its words. While it is open, it alone takes the input (`docs/specs/editeur.md` §17.3). Who
//! asked hears the answer: the window of settings, or the window of the modules.

use t3dd_metal_bridge::MainThreadMarker;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use crate::panes::{Pane, PaneKind, Place};
use crate::presenter::Gpu;
use crate::text::Text;
use crate::widgets::{Button, Dialog, DialogIntent, DialogKind, DialogWords, Event, Look};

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

    /// What it asks, as the component of a dialog reads it.
    fn kind(&self) -> DialogKind {
        DialogKind::Confirm {
            danger: self.danger,
        }
    }
}

/// A dialog open in its window.
#[derive(Debug)]
pub(crate) struct DialogWindow {
    pub(crate) pane: Pane,
    question: Question,
    /// The component of the dialog, the content of the window.
    dialog: Dialog,
}

/// The bytes the field of a dialog holds: a question has none.
const NO_FIELD: usize = 0;

impl DialogWindow {
    /// Opens the dialog of `question` centred over `over`, at the density of `look`, its window
    /// the size the component asks. Off the images: it makes a window and its surface.
    pub(crate) fn open(
        (event_loop, gpu): (&ActiveEventLoop, &mut Gpu),
        (over, main): (&Window, MainThreadMarker),
        (text, look): (&Text, &Look),
        question: Question,
    ) -> Result<Self, String> {
        let words = question.words();
        let kind = question.kind();
        let (width, height) = Dialog::size(kind, (text, look), &words);
        let dialog = Dialog::in_window(kind, (text, look), (&words, NO_FIELD));
        let scale = over.scale_factor();
        let size = (width as f64 / scale, height as f64 / scale);
        let pane = Pane::open(
            (event_loop, gpu),
            PaneKind::Dialog { title: "" },
            Place::Centred(over),
            size,
            main,
        )?;
        pane.window.set_title(&question.title);
        Ok(Self {
            pane,
            question,
            dialog,
        })
    }

    /// The size of its content, in pixels.
    fn size(&self) -> (i64, i64) {
        let bounds = self.pane.bounds();
        (bounds.w, bounds.h)
    }

    /// Takes `event`, in the pixels of its window: what was answered.
    pub(crate) fn event(&mut self, event: Event<'_>, (text, look): (&Text, &Look)) -> DialogIntent {
        self.pane.stale = true;
        let size = self.size();
        self.dialog
            .event_window(event, (text, look), &self.question.words(), size)
    }

    /// The middle of its button `index` (0 the default, 1 the one that cancels), in the pixels
    /// of its window, where the component lays them (at the bottom, at the end, the default
    /// last): where the self-test presses them.
    pub(crate) fn button_middle(&self, (text, look): (&Text, &Look), index: usize) -> (f32, f32) {
        let (width, height) = self.size();
        let y = height - look.dialog_padding - look.control / 2;
        let confirm = Button::width(text, look, self.question.confirm);
        let confirm_x = width - look.dialog_padding - confirm;
        let x = if index == 0 {
            confirm_x + confirm / 2
        } else {
            let cancel = Button::width(text, look, self.question.cancel);
            confirm_x - look.gap - cancel + cancel / 2
        };
        (x as f32, y as f32)
    }

    /// Draws it into its window and presents it, when it changed.
    pub(crate) fn draw(
        &mut self,
        gpu: &mut Gpu,
        (text, look): (&Text, &Look),
        main: MainThreadMarker,
    ) -> Result<(), String> {
        self.pane.begin(gpu, main)?;
        let size = self.size();
        let words = self.question.words();
        self.dialog
            .draw_window(&mut self.pane.canvas, (text, look), &words, size);
        self.pane.present(gpu)
    }
}
