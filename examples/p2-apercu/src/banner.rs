//! The status banner at the top of the image: the name, the graphics adapter, the size of the
//! image, the images per second, the mean and the worst time of an image, the entities of the
//! world. Its text is written again twice a second, in a room reserved once; it is drawn at every
//! image from that text, without allocation.

use std::fmt::Write as _;

use crate::canvas::{Canvas, Pixel, rgb};
use crate::font;

/// The room reserved for the text of the banner, in bytes.
const TEXT_BYTES: usize = 256;

/// The side of a dot of the font, in points.
const DOT_POINTS: f64 = 1.5;

/// The space around the text, in dots.
const PADDING_DOTS: i64 = 3;

/// The background of the banner.
const BACKGROUND: Pixel = rgb(10, 10, 14);

/// The text of the banner.
const INK: Pixel = rgb(235, 235, 235);

/// The line under the banner.
const RULE: Pixel = rgb(0, 220, 255);

/// What the banner says.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Figures<'a> {
    /// The graphics adapter.
    pub(crate) adapter: &'a str,
    /// The path of Metal.
    pub(crate) api: &'a str,
    /// The size of the image, in pixels.
    pub(crate) width: u32,
    /// See `width`.
    pub(crate) height: u32,
    /// The images presented per second, over the last half second.
    pub(crate) per_second: f64,
    /// The mean time of an image over the last half second, in milliseconds.
    pub(crate) mean_ms: f64,
    /// The worst time of an image over the last half second, in milliseconds.
    pub(crate) worst_ms: f64,
    /// The entities of the world.
    pub(crate) entities: u64,
    /// Whether the world is paused.
    pub(crate) paused: bool,
}

/// The banner and its text.
#[derive(Debug)]
pub(crate) struct Banner {
    text: String,
}

impl Banner {
    /// A banner that says the name alone, until its first figures.
    pub(crate) fn new(name: &str) -> Self {
        let mut text = String::with_capacity(TEXT_BYTES);
        text.push_str(name);
        Self { text }
    }

    /// Writes `figures` in the text, after `name`. In the room reserved: no allocation while the
    /// text fits it.
    pub(crate) fn update(&mut self, name: &str, figures: &Figures<'_>) {
        self.text.clear();
        let _ = write!(
            self.text,
            "{name} | {} | {} | {}×{} | {:.1} IMG/S | MEAN {:.2} MS | WORST {:.2} MS | {} ENTITIES{}",
            figures.adapter,
            figures.api,
            figures.width,
            figures.height,
            figures.per_second,
            figures.mean_ms,
            figures.worst_ms,
            figures.entities,
            if figures.paused { " (PAUSED)" } else { "" },
        );
    }

    /// Draws the banner across the top of `canvas`, `scale` pixels to the point.
    pub(crate) fn draw(&self, canvas: &mut Canvas, scale: f64) {
        let dot = (DOT_POINTS * scale).round().max(1.0) as i64;
        let height = (font::GLYPH_HEIGHT + 2 * PADDING_DOTS) * dot;
        let width = i64::from(canvas.width());
        canvas.fill(0, 0, width, height, BACKGROUND);
        canvas.fill(0, height, width, 1, RULE);
        font::draw(
            canvas,
            PADDING_DOTS * dot,
            PADDING_DOTS * dot,
            dot,
            INK,
            &self.text,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_says_the_figures_and_keeps_its_room() {
        let mut banner = Banner::new("TRILLION3D DESKTOP");
        let room = banner.text.capacity();
        let figures = Figures {
            adapter: "Apple M2 Max",
            api: "Metal 3",
            width: 2560,
            height: 1600,
            per_second: 119.94,
            mean_ms: 8.337,
            worst_ms: 12.5,
            entities: 4000,
            paused: true,
        };
        banner.update("TRILLION3D DESKTOP", &figures);
        assert_eq!(
            banner.text,
            "TRILLION3D DESKTOP | Apple M2 Max | Metal 3 | 2560×1600 | 119.9 IMG/S | MEAN 8.34 MS \
             | WORST 12.50 MS | 4000 ENTITIES (PAUSED)"
        );
        assert_eq!(banner.text.capacity(), room, "written in its room");
        let mut canvas = Canvas::with_capacity(64 * 64);
        canvas.resize(64, 64);
        banner.draw(&mut canvas, 1.0);
    }
}
