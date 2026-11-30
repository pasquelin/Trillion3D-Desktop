//! The status bar at the bottom of the window, on one line: the images per second, the mean and the
//! worst time of an image, the entities of the world and what their step and their drawing cost,
//! the entity chosen, the tool, then the graphics adapter, Metal and the size of the image. Its text
//! is written twice a second, in a room reserved once, from the figures the panel reads too (one
//! source); it is painted into the layer the images are copied from, again only when it changed.

use std::fmt::Write as _;

use crate::canvas::Canvas;
use crate::editor::palette;
use crate::font;
use crate::panel::Rect;

/// The room reserved for the line, in bytes.
const LINE_BYTES: usize = 320;

/// The side of a dot of the font, in points.
const DOT_POINTS: f64 = 1.5;

/// The space around the text, in dots.
const PADDING_DOTS: i64 = 3;

/// What the status bar and the panel say.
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
    /// The number of the entity chosen, if one is.
    pub(crate) chosen: Option<u32>,
    /// The name of the tool of the mouse in the view.
    pub(crate) tool: &'a str,
}

#[cfg(test)]
impl Figures<'static> {
    /// Figures for the tests.
    pub(crate) const EXAMPLE: Self = Self {
        adapter: "Apple M2 Max",
        api: "Metal 3",
        width: 2560,
        height: 1600,
        per_second: 119.94,
        mean_ms: 8.337,
        worst_ms: 12.5,
        entities: 4000,
        making: None,
        world_ms: 0.126,
        drawing_ms: 1.5,
        panel_ms: 0.05,
        paused: false,
        chosen: None,
        tool: "PICK",
    };
}

/// The status bar and its line.
#[derive(Debug)]
pub(crate) struct Status {
    line: String,
    /// Whether the layer holds what it says.
    stale: bool,
}

impl Status {
    /// A status bar that says nothing until its first figures.
    pub(crate) fn new() -> Self {
        Self {
            line: String::with_capacity(LINE_BYTES),
            stale: true,
        }
    }

    /// Writes `figures` in the line. In the room reserved: no allocation while it fits it.
    pub(crate) fn update(&mut self, figures: &Figures<'_>) {
        let line = &mut self.line;
        line.clear();
        let _ = write!(
            line,
            "{:.1} IMG/S | IMAGE {:.2} MS, WORST {:.2} | {} ENTITIES",
            figures.per_second, figures.mean_ms, figures.worst_ms, figures.entities,
        );
        if let Some(making) = figures.making {
            let _ = write!(line, " (MAKING {making})");
        }
        if figures.paused {
            line.push_str(", PAUSED");
        }
        let _ = write!(
            line,
            " | WORLD {:.2} MS | DRAWING {:.2} MS | CHOSEN ",
            figures.world_ms, figures.drawing_ms,
        );
        let _ = match figures.chosen {
            Some(number) => write!(line, "{number}"),
            None => write!(line, "NONE"),
        };
        let _ = write!(
            line,
            " | TOOL {} | {} | {} | {}×{}",
            figures.tool, figures.adapter, figures.api, figures.width, figures.height,
        );
        self.stale = true;
    }

    /// The layer under it was drawn again: it is painted again.
    pub(crate) fn layer_redrawn(&mut self) {
        self.stale = true;
    }

    /// Paints the line in `rect` of `layer`, `scale` pixels to the point, if it changed since.
    pub(crate) fn paint(&mut self, layer: &mut Canvas, rect: Rect, scale: f64) {
        if !self.stale {
            return;
        }
        self.stale = false;
        let dot = dot_px(scale);
        layer.fill(rect.x, rect.y, rect.width, rect.height, palette::BAR);
        let room = rect.width / dot - 2 * PADDING_DOTS;
        let text = font::prefix_within(&self.line, room);
        let (x, y) = (rect.x + PADDING_DOTS * dot, rect.y + PADDING_DOTS * dot);
        font::draw(layer, x, y, dot, palette::NAME, text);
    }
}

/// The side of a dot of the status bar, in pixels, at `scale` pixels to the point.
fn dot_px(scale: f64) -> i64 {
    (DOT_POINTS * scale).round().max(1.0) as i64
}

/// The height of the status bar, in pixels, at `scale` pixels to the point.
pub(crate) fn height_px(scale: f64) -> i64 {
    (font::GLYPH_HEIGHT + 2 * PADDING_DOTS) * dot_px(scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_says_the_figures_and_keeps_its_room() {
        let mut status = Status::new();
        let room = status.line.capacity();
        status.update(&Figures {
            making: Some(40000),
            paused: true,
            chosen: Some(12),
            ..Figures::EXAMPLE
        });
        assert_eq!(
            status.line,
            "119.9 IMG/S | IMAGE 8.34 MS, WORST 12.50 | 4000 ENTITIES (MAKING 40000), PAUSED \
             | WORLD 0.13 MS | DRAWING 1.50 MS | CHOSEN 12 | TOOL PICK | Apple M2 Max | Metal 3 \
             | 2560×1600"
        );
        assert_eq!(status.line.capacity(), room, "written in its room");
        let mut canvas = Canvas::with_capacity(640 * 64);
        canvas.resize(640, 64);
        let rect = Rect {
            x: 0,
            y: 40,
            width: 640,
            height: height_px(1.0),
        };
        status.paint(&mut canvas, rect, 1.0);
        assert_eq!(canvas.pixel(0, 40), Some(palette::BAR));
        assert_eq!(canvas.pixel(0, 0), Some(crate::canvas::Pixel::default()));
    }
}
