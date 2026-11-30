//! The status banner at the top of the image, on two lines: the name, the graphics adapter, Metal
//! and the size of the image; then the images per second, the mean and the worst time of an image,
//! the entities of the world and what their step and their drawing cost. Its text is written again
//! twice a second, in a room reserved once; it is drawn at every image from that text, without
//! allocation.

use std::fmt::Write as _;

use crate::canvas::{Canvas, Pixel, rgb};
use crate::font;

/// The room reserved for a line of the banner, in bytes.
const LINE_BYTES: usize = 256;

/// The side of a dot of the font, in points.
const DOT_POINTS: f64 = 1.5;

/// The space around the text, and between its lines, in dots.
const PADDING_DOTS: i64 = 3;

/// The lines of the banner.
const LINES: usize = 2;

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
    /// The entities of the world being made, if one is.
    pub(crate) making: Option<u64>,
    /// The mean time of a step of the world, in milliseconds.
    pub(crate) world_ms: f64,
    /// The mean time of the drawing of the world (its squares, or the view in space), in
    /// milliseconds.
    pub(crate) drawing_ms: f64,
    /// The mean time of the drawing of the panel, in milliseconds.
    pub(crate) panel_ms: f64,
    /// Whether the world is paused.
    pub(crate) paused: bool,
}

/// The banner and its two lines.
#[derive(Debug)]
pub(crate) struct Banner {
    lines: [String; LINES],
}

impl Banner {
    /// A banner that says the name alone, until its first figures.
    pub(crate) fn new(name: &str) -> Self {
        let mut first = String::with_capacity(LINE_BYTES);
        first.push_str(name);
        Self {
            lines: [first, String::with_capacity(LINE_BYTES)],
        }
    }

    /// Writes `figures` in the lines, after `name`. In the room reserved: no allocation while
    /// the lines fit it.
    pub(crate) fn update(&mut self, name: &str, figures: &Figures<'_>) {
        let [identity, numbers] = &mut self.lines;
        identity.clear();
        let _ = write!(
            identity,
            "{name} | {} | {} | {}×{}",
            figures.adapter, figures.api, figures.width, figures.height,
        );
        numbers.clear();
        let _ = write!(
            numbers,
            "{:.1} IMG/S | MEAN {:.2} MS | WORST {:.2} MS | {} ENTITIES",
            figures.per_second, figures.mean_ms, figures.worst_ms, figures.entities,
        );
        if let Some(making) = figures.making {
            let _ = write!(numbers, " (MAKING {making})");
        }
        let _ = write!(
            numbers,
            " | WORLD {:.2} MS | DRAWING {:.2} MS",
            figures.world_ms, figures.drawing_ms,
        );
        if figures.paused {
            numbers.push_str(" | PAUSED");
        }
    }

    /// Draws the banner across the top of `canvas`, `scale` pixels to the point.
    pub(crate) fn draw(&self, canvas: &mut Canvas, scale: f64) {
        let dot = dot_px(scale);
        let line = (font::GLYPH_HEIGHT + PADDING_DOTS) * dot;
        let height = height_px(scale);
        let width = i64::from(canvas.width());
        canvas.fill(0, 0, width, height, BACKGROUND);
        canvas.fill(0, height, width, 1, RULE);
        for (index, text) in (0..).zip(&self.lines) {
            let top = PADDING_DOTS * dot + index * line;
            font::draw(canvas, PADDING_DOTS * dot, top, dot, INK, text);
        }
    }
}

/// The side of a dot of the banner, in pixels, at `scale` pixels to the point.
fn dot_px(scale: f64) -> i64 {
    (DOT_POINTS * scale).round().max(1.0) as i64
}

/// The height of the banner, in pixels, at `scale` pixels to the point; its rule is the row under
/// it.
pub(crate) fn height_px(scale: f64) -> i64 {
    let dot = dot_px(scale);
    PADDING_DOTS * dot + (font::GLYPH_HEIGHT + PADDING_DOTS) * dot * LINES as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_says_the_figures_and_keeps_its_room() {
        let mut banner = Banner::new("TRILLION3D DESKTOP");
        let rooms = banner.lines.each_ref().map(String::capacity);
        let figures = Figures {
            adapter: "Apple M2 Max",
            api: "Metal 3",
            width: 2560,
            height: 1600,
            per_second: 119.94,
            mean_ms: 8.337,
            worst_ms: 12.5,
            entities: 4000,
            making: Some(40000),
            world_ms: 0.126,
            drawing_ms: 1.5,
            panel_ms: 0.05,
            paused: true,
        };
        banner.update("TRILLION3D DESKTOP", &figures);
        assert_eq!(
            banner.lines[0],
            "TRILLION3D DESKTOP | Apple M2 Max | Metal 3 | 2560×1600"
        );
        assert_eq!(
            banner.lines[1],
            "119.9 IMG/S | MEAN 8.34 MS | WORST 12.50 MS | 4000 ENTITIES (MAKING 40000) \
             | WORLD 0.13 MS | DRAWING 1.50 MS | PAUSED"
        );
        assert_eq!(
            banner.lines.each_ref().map(String::capacity),
            rooms,
            "written in their room"
        );
        let mut canvas = Canvas::with_capacity(64 * 64);
        canvas.resize(64, 64);
        banner.draw(&mut canvas, 1.0);
    }
}
