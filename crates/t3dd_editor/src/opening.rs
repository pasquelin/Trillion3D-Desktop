//! What the first image of the main window needs, made at the opening on a thread of its own
//! (`editeur.md`, amendment 7): the text, its fonts read and its lines and glyphs made for the
//! density of the window, and the two images of the window (the layer and the image composed),
//! their memory taken at the size of the window. All of it is made while the window, the device,
//! the surface and the session open on the thread of the window, so that the first image finds it
//! ready instead of making it.
//!
//! The thread lives for the opening alone. It reads the fonts at once; it is told the density and
//! the size of the window once the window is made, makes the rest, and is joined before the first
//! image. If it cannot be started, the same is made on the thread of the window, as before: the
//! opening is slower, never wrong. An opening that fails before the window is made lets the
//! thread end by itself once the fonts are read.

use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use t3dd_controls::canvas::Canvas;
use t3dd_controls::settings::TextValues;
use t3dd_controls::text::Text;

/// Fixed (name): the thread that makes the opening ready, as a profiler lists it.
const OPENING_THREAD: &str = "opening";

/// What is known before the window is made: the font asked (the sans-serif of the system without
/// one) and the settings of the text.
#[derive(Debug, Clone)]
pub(crate) struct Fonts {
    pub(crate) font: Option<PathBuf>,
    pub(crate) values: TextValues,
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
    /// The fonts read on its thread, which waits for the window.
    Thread(JoinHandle<Option<Made>>, Sender<WindowFacts>),
    /// No thread could be started: made on the thread of the window when taken.
    Here(Box<Fonts>),
}

/// The opening told the window, not yet taken.
pub(crate) enum Sized {
    /// Made on its thread.
    Thread(JoinHandle<Option<Made>>),
    /// Made on the thread of the window when taken.
    Here(Box<Fonts>, WindowFacts),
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
    let text = Text::load(fonts.font.as_deref(), &fonts.values);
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
            Ok(thread) => Self::Thread(thread, tell),
            Err(_) => Self::Here(Box::new(fonts)),
        }
    }

    /// Tells the window made: its thread makes the rest now.
    pub(crate) fn sized(self, facts: WindowFacts) -> Sized {
        match self {
            // A thread already ended says so when taken.
            Self::Thread(thread, tell) => {
                let _ = tell.send(facts);
                Sized::Thread(thread)
            }
            Self::Here(fonts) => Sized::Here(fonts, facts),
        }
    }
}

impl Sized {
    /// What was made, waited for if its thread has not finished, and how long the thread of the
    /// window waited for it; an error if the thread stopped without it.
    pub(crate) fn take(self) -> Result<(Made, Duration), String> {
        let began = Instant::now();
        let made = match self {
            Self::Thread(thread) => match thread.join() {
                Ok(Some(made)) => made,
                _ => {
                    return Err("the thread that makes the opening ready stopped".to_owned());
                }
            },
            Self::Here(fonts, facts) => finish(read(&fonts), facts),
        };
        Ok((made, began.elapsed()))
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
        }
    }

    /// Fixed (structure): the window of the tests: 64 by 48 pixels, on a screen of twice as many
    /// each way, at two pixels to the point.
    const FACTS: WindowFacts = WindowFacts {
        scale: 2.0,
        largest_pixels: 128 * 96,
        size: (64, 48),
    };

    fn take(sized: Sized) -> Made {
        match sized.take() {
            Ok((made, _)) => made,
            Err(message) => panic!("{message}"),
        }
    }

    /// What the first image needs is ready: the text for the density of the window, so that the
    /// image does not make it again; the two images at the size of the window. On its thread as on
    /// the thread of the window.
    #[test]
    fn the_opening_is_ready_for_the_density_and_the_size_of_the_window() {
        for sized in [
            Opening::start(fonts()).sized(FACTS),
            Opening::Here(Box::new(fonts())).sized(FACTS),
        ] {
            let made = take(sized);
            assert_eq!(made.text.scale(), FACTS.scale);
            for canvas in [&made.layer, &made.frame] {
                assert_eq!((canvas.width(), canvas.height()), FACTS.size);
            }
        }
    }

    /// The text is made the same on its thread as on the thread of the window: the same lines.
    #[test]
    fn the_text_made_on_its_thread_measures_as_the_one_made_here() {
        let threaded = take(Opening::start(fonts()).sized(FACTS)).text;
        let here = take(Opening::Here(Box::new(fonts())).sized(FACTS)).text;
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
        let Opening::Thread(thread, tell) = Opening::start(fonts()) else {
            panic!("the thread of the opening starts");
        };
        drop(tell);
        assert!(matches!(thread.join(), Ok(None)));
    }
}
