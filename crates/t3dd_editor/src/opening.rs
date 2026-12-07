//! What the first image of the main window needs, made at the opening on a thread of its own
//! (`editeur.md`, amendment 7): the text, its fonts read and its lines and glyphs made for the
//! density of the window, and the two images of the window (the layer and the image composed),
//! their memory taken at the size of the window. All of it is made while the device, the surface
//! and the session open on the thread of the window, so that the first image finds it ready
//! instead of making it (half of that image's time, measured).
//!
//! The thread lives for the opening alone: it is started once the window gives its density and its
//! size, and joined before the first image. If it cannot be started, the same is made on the
//! thread of the window, as before: the opening is slower, never wrong.

use std::path::PathBuf;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use t3dd_controls::canvas::Canvas;
use t3dd_controls::settings::TextValues;
use t3dd_controls::text::Text;

/// Fixed (name): the thread that makes the opening ready, as a profiler lists it.
const OPENING_THREAD: &str = "opening";

/// What the opening makes: the font asked (the sans-serif of the system without one), the
/// settings of the text, the pixels to the point the text is made ready for; the most pixels an
/// image of the window may have (the largest screen), and the size of the window in pixels.
#[derive(Debug, Clone)]
pub(crate) struct Recipe {
    pub(crate) font: Option<PathBuf>,
    pub(crate) values: TextValues,
    pub(crate) scale: f64,
    pub(crate) largest_pixels: usize,
    pub(crate) size: (u32, u32),
}

/// What the first image needs, made, and how long it took to make.
pub(crate) struct Made {
    pub(crate) text: Text,
    /// The layer the frame, the rails and the panels are painted into, and the image composed:
    /// each able to hold the largest screen, and at the size of the window, every page of it
    /// touched once.
    pub(crate) layer: Canvas,
    pub(crate) frame: Canvas,
    pub(crate) made_in: Duration,
}

/// The opening being made, on its thread or, failing one, still to be made.
pub(crate) enum Opening {
    /// Made on its thread.
    Thread(JoinHandle<Made>),
    /// No thread could be started: made on the thread of the window when taken.
    Here(Recipe),
}

/// A canvas able to hold `largest_pixels`, at `size`: its pixels written once, so that the first
/// image does not take its memory from the system page by page.
fn canvas(largest_pixels: usize, (width, height): (u32, u32)) -> Canvas {
    let mut canvas = Canvas::with_capacity(largest_pixels);
    canvas.resize(width, height);
    canvas
}

/// What `recipe` asks, made now.
fn make(recipe: Recipe) -> Made {
    let began = Instant::now();
    let mut text = Text::load(recipe.font.as_deref(), &recipe.values);
    text.prepare(recipe.scale);
    let layer = canvas(recipe.largest_pixels, recipe.size);
    let frame = canvas(recipe.largest_pixels, recipe.size);
    Made {
        text,
        layer,
        frame,
        made_in: began.elapsed(),
    }
}

impl Opening {
    /// Starts making what `recipe` asks.
    pub(crate) fn start(recipe: Recipe) -> Self {
        let held = recipe.clone();
        match std::thread::Builder::new()
            .name(OPENING_THREAD.to_owned())
            .spawn(move || make(held))
        {
            Ok(thread) => Self::Thread(thread),
            Err(_) => Self::Here(recipe),
        }
    }

    /// What was made, waited for if its thread has not finished, and how long the thread of the
    /// window waited for it; an error if the thread stopped without it.
    pub(crate) fn take(self) -> Result<(Made, Duration), String> {
        let began = Instant::now();
        let made = match self {
            Self::Thread(thread) => thread
                .join()
                .map_err(|_| "the thread that makes the opening ready stopped".to_owned())?,
            Self::Here(recipe) => make(recipe),
        };
        Ok((made, began.elapsed()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_controls::text::Style;

    /// Fixed (structure): the opening of the tests: a window of 64 by 48 pixels, on a screen of
    /// twice as many each way, at two pixels to the point.
    fn recipe() -> Recipe {
        Recipe {
            font: None,
            values: TextValues::default(),
            scale: 2.0,
            largest_pixels: 128 * 96,
            size: (64, 48),
        }
    }

    fn take(opening: Opening) -> Made {
        match opening.take() {
            Ok((made, _)) => made,
            Err(message) => panic!("{message}"),
        }
    }

    /// What the first image needs is ready: the text for the density of the window, so that the
    /// image does not make it again; the two images at the size of the window. On its thread as on
    /// the thread of the window.
    #[test]
    fn the_opening_is_ready_for_the_density_and_the_size_of_the_window() {
        for opening in [Opening::start(recipe()), Opening::Here(recipe())] {
            let made = take(opening);
            assert_eq!(made.text.scale(), recipe().scale);
            for canvas in [&made.layer, &made.frame] {
                assert_eq!((canvas.width(), canvas.height()), recipe().size);
            }
        }
    }

    /// The text is made the same on its thread as on the thread of the window: the same lines.
    #[test]
    fn the_text_made_on_its_thread_measures_as_the_one_made_here() {
        let threaded = take(Opening::start(recipe())).text;
        let here = take(Opening::Here(recipe())).text;
        for style in [Style::Label, Style::Body, Style::Title, Style::Value] {
            assert_eq!(threaded.line_height(style), here.line_height(style));
            assert_eq!(
                threaded.width(style, "Réglages"),
                here.width(style, "Réglages")
            );
        }
    }
}
