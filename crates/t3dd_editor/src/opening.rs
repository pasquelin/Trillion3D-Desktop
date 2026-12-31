//! What the first image of the main window needs, made at the opening on a thread of its own
//! (`009-editeur`): the text, its fonts read and its lines and glyphs made for the
//! density of the window, and the two images of the window (the layer and the image composed),
//! their memory taken at the size of the window. All of it is made while the window, the device,
//! the surface and the session open on the thread of the window, so that the first image finds it
//! ready instead of making it.
//!
//! The thread lives for the opening alone. It reads the fonts at once; it is told the density and
//! the size of the window once the window is made, makes the rest, and is joined before the first
//! image. If it cannot be started, or stops without what it was to make, the same is made on the
//! thread of the window, as before: the opening is slower, never wrong. An opening that fails
//! before the window is made lets the thread end by itself once the fonts are read; one that fails
//! after it joins the thread as it lets go of it.

use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use t3dd_controls::canvas::Canvas;
use t3dd_controls::settings::TextValues;
use t3dd_controls::text::{FontSources, ShippedFont, Text};

use crate::labels::Language;

/// Fixed (name): the thread that makes the opening ready, as a profiler lists it.
const OPENING_THREAD: &str = "opening";

/// What is known before the window is made: the font asked (the sans-serif of the system without
/// one) and the settings of the text.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Fonts {
    pub(crate) font: Option<PathBuf>,
    pub(crate) values: TextValues,
    /// The language, whose forms the ideographs take.
    pub(crate) language: Language,
}

/// The fonts the editor ships, as the text takes them: read once a letter needs them.
fn shipped() -> &'static [ShippedFont] {
    static SHIPPED: std::sync::LazyLock<Vec<ShippedFont>> = std::sync::LazyLock::new(|| {
        let given = |font: &t3dd_fonts::Font| ShippedFont {
            language: font.language,
            data: font.data,
        };
        t3dd_fonts::FONTS.iter().map(given).collect()
    });
    &SHIPPED
}

/// What the window says once made: the pixels to the point the text is made ready for, the most
/// pixels an image of the window may have (the largest screen), its size in pixels.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WindowFacts {
    pub(crate) scale: f64,
    pub(crate) largest_pixels: usize,
    pub(crate) size: (u32, u32),
}

/// What the first image needs, made, and what making it cost.
pub(crate) struct Made {
    pub(crate) text: Text,
    /// The layer the frame, the rails and the panels are painted into, and the image composed:
    /// each able to hold the largest screen, and at the size of the window, every page of it
    /// touched once.
    pub(crate) layer: Canvas,
    pub(crate) frame: Canvas,
    /// How long the fonts took to read, and the rest to make once the window was known.
    pub(crate) read_in: Duration,
    pub(crate) ready_in: Duration,
}

/// The opening started, the window not yet made.
pub(crate) enum Opening {
    /// The fonts read on its thread, which waits for the window; the fonts kept, to make it all
    /// on the thread of the window should the thread stop.
    Thread(JoinHandle<Option<Made>>, Sender<WindowFacts>, Box<Fonts>),
    /// No thread could be started: made on the thread of the window when taken.
    Here(Box<Fonts>),
}

/// The opening told the window, not yet taken: its thread, if one makes it, and what to make it
/// all again with on the thread of the window. Let go of untaken (the opening failed), it joins
/// its thread.
pub(crate) struct Told {
    thread: Option<JoinHandle<Option<Made>>>,
    fonts: Box<Fonts>,
    facts: WindowFacts,
}

/// Where what the first image needs was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MadeOn {
    /// On its thread, during the opening.
    Thread,
    /// On the thread of the window: no thread could be started.
    Window,
    /// On the thread of the window, its thread having stopped without it (it failed).
    WindowAfterTheThreadFailed,
    /// On the thread of the window, its thread having ended without it (it never heard of the
    /// window).
    WindowAfterTheThreadEnded,
}

/// A canvas able to hold `largest_pixels`, at `size`: its pixels written once, so that the first
/// image does not take its memory from the system page by page.
fn canvas(largest_pixels: usize, (width, height): (u32, u32)) -> Canvas {
    let mut canvas = Canvas::with_capacity(largest_pixels);
    canvas.resize(width, height);
    canvas
}

/// The text of `fonts`, read now, and how long it took.
fn read(fonts: &Fonts) -> (Text, Duration) {
    let began = Instant::now();
    let sources = FontSources {
        path: fonts.font.as_deref(),
        shipped: shipped(),
        language: fonts.language.code(),
    };
    let text = Text::load_from(&sources, &fonts.values);
    (text, began.elapsed())
}

/// `text`, read in `read_in`, made ready for the window `facts` describes, with its two images.
fn finish((mut text, read_in): (Text, Duration), facts: WindowFacts) -> Made {
    let began = Instant::now();
    text.prepare(facts.scale);
    let layer = canvas(facts.largest_pixels, facts.size);
    let frame = canvas(facts.largest_pixels, facts.size);
    Made {
        text,
        layer,
        frame,
        read_in,
        ready_in: began.elapsed(),
    }
}

impl Opening {
    /// Starts reading the fonts of `fonts`.
    pub(crate) fn start(fonts: Fonts) -> Self {
        let (tell, told) = channel();
        let held = fonts.clone();
        match std::thread::Builder::new()
            .name(OPENING_THREAD.to_owned())
            .spawn(move || {
                let text = read(&held);
                // No window: the opening failed, nothing is made.
                let facts = told.recv().ok()?;
                Some(finish(text, facts))
            }) {
            Ok(thread) => Self::Thread(thread, tell, Box::new(fonts)),
            Err(_) => Self::Here(Box::new(fonts)),
        }
    }

    /// Tells the window made: its thread makes the rest now.
    pub(crate) fn told(self, facts: WindowFacts) -> Told {
        match self {
            // A thread already ended says so when taken.
            Self::Thread(thread, tell, fonts) => {
                let _ = tell.send(facts);
                Told {
                    thread: Some(thread),
                    fonts,
                    facts,
                }
            }
            Self::Here(fonts) => Told {
                thread: None,
                fonts,
                facts,
            },
        }
    }
}

impl Told {
    /// What was made, waited for if its thread has not finished; where it was made, and how long
    /// the thread of the window waited for it. A thread that stopped without it costs the opening
    /// its time, never the opening: it is made here.
    pub(crate) fn take(mut self) -> (Made, MadeOn, Duration) {
        let began = Instant::now();
        let thread = self.thread.take().map(JoinHandle::join);
        let (made, on) = match thread {
            Some(Ok(Some(made))) => (made, MadeOn::Thread),
            None => (self.here(), MadeOn::Window),
            Some(Err(_)) => (self.here(), MadeOn::WindowAfterTheThreadFailed),
            Some(Ok(None)) => (self.here(), MadeOn::WindowAfterTheThreadEnded),
        };
        (made, on, began.elapsed())
    }

    /// All of it made on the thread of the window.
    fn here(&self) -> Made {
        finish(read(&self.fonts), self.facts)
    }
}

impl Drop for Told {
    /// An opening failed after its window: its thread is joined, never left running.
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_controls::text::Style;

    fn fonts() -> Fonts {
        Fonts {
            font: None,
            values: TextValues::default(),
            language: Language::French,
        }
    }

    /// Fixed (structure): the window of the tests: 64 by 48 pixels, on a screen of twice as many
    /// each way, at two pixels to the point.
    const FACTS: WindowFacts = WindowFacts {
        scale: 2.0,
        largest_pixels: 128 * 96,
        size: (64, 48),
    };

    fn take(told: Told) -> Made {
        told.take().0
    }

    /// The opening told the window, its thread being `thread`.
    fn told_with(thread: JoinHandle<Option<Made>>) -> Told {
        Told {
            thread: Some(thread),
            fonts: Box::new(fonts()),
            facts: FACTS,
        }
    }

    /// What the first image needs is ready: the text for the density of the window, so that the
    /// image does not make it again; the two images at the size of the window. On its thread as on
    /// the thread of the window.
    #[test]
    fn the_opening_is_ready_for_the_density_and_the_size_of_the_window() {
        for (told, on) in [
            (Opening::start(fonts()).told(FACTS), MadeOn::Thread),
            (Opening::Here(Box::new(fonts())).told(FACTS), MadeOn::Window),
        ] {
            let (made, made_on, _) = told.take();
            assert_eq!(made_on, on);
            assert_eq!(made.text.scale(), FACTS.scale);
            for canvas in [&made.layer, &made.frame] {
                assert_eq!((canvas.width(), canvas.height()), FACTS.size);
            }
        }
    }

    /// The text is made the same on its thread as on the thread of the window: the same lines.
    #[test]
    fn the_text_made_on_its_thread_measures_as_the_one_made_here() {
        let threaded = take(Opening::start(fonts()).told(FACTS)).text;
        let here = take(Opening::Here(Box::new(fonts())).told(FACTS)).text;
        for style in [Style::Label, Style::Body, Style::Title, Style::Value] {
            assert_eq!(threaded.line_height(style), here.line_height(style));
            assert_eq!(
                threaded.width(style, "Réglages"),
                here.width(style, "Réglages")
            );
        }
    }

    /// An opening that fails before its window is made lets its thread end by itself: nothing
    /// waits for a window that never comes.
    #[test]
    fn an_opening_left_before_its_window_ends_its_thread() {
        let Opening::Thread(thread, tell, _) = Opening::start(fonts()) else {
            panic!("the thread of the opening starts");
        };
        drop(tell);
        assert!(matches!(thread.join(), Ok(None)));
    }

    /// A thread that stops without what it was to make, failed or ended, costs the opening its
    /// time, never the opening: all of it is made on the thread of the window, and says so.
    #[test]
    fn a_thread_that_stops_without_the_opening_leaves_it_made_here() {
        let failed = std::thread::spawn(|| -> Option<Made> {
            std::panic::resume_unwind(Box::new(()));
        });
        let ended = std::thread::spawn(|| None);
        for (thread, on) in [
            (failed, MadeOn::WindowAfterTheThreadFailed),
            (ended, MadeOn::WindowAfterTheThreadEnded),
        ] {
            let (made, made_on, _) = told_with(thread).take();
            assert_eq!(made_on, on);
            assert_eq!(made.text.scale(), FACTS.scale);
            assert_eq!((made.layer.width(), made.layer.height()), FACTS.size);
        }
    }

    /// An opening that fails after its window joins its thread as it lets go of it.
    #[test]
    fn an_opening_let_go_after_its_window_joins_its_thread() {
        let (done, finished) = channel();
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            let _ = done.send(());
            None
        });
        drop(told_with(thread));
        assert!(
            finished.try_recv().is_ok(),
            "the thread ended before the drop returned"
        );
    }
}
