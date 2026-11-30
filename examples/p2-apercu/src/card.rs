//! The patterns under the live elements: the background of the view in space, the test card, and
//! a field of colors.
//!
//! The test card: color bars, gradients, a checkerboard, a patch of single-pixel lines, a circle
//! and a frame of one pixel at the edge of the image. Drawn once per size of the image, never per
//! image shown: the frames copy it.
//!
//! What each part proves: the frame, that the image is whole and not cropped; the single-pixel
//! lines, that it is sharp (one pixel of the image is one pixel of the screen, never resampled);
//! the circle, that it is not stretched; the bars and the gradients, that the colors and their
//! order are right.

use crate::canvas::{Canvas, Pixel, rgb};

/// The background, between the parts.
const BACKGROUND: Pixel = rgb(24, 24, 28);

/// The frame of one pixel at the very edge of the image.
const EDGE: Pixel = rgb(255, 255, 255);

/// The thickness of the edge frame, in pixels of the image.
const EDGE_PIXELS: i64 = 1;

/// The bars, left to right.
const BARS: [Pixel; 8] = [
    rgb(255, 255, 255),
    rgb(255, 255, 0),
    rgb(0, 255, 255),
    rgb(0, 255, 0),
    rgb(255, 0, 255),
    rgb(255, 0, 0),
    rgb(0, 0, 255),
    rgb(0, 0, 0),
];

/// The gradients, top to bottom: each goes from black to this color, left to right.
const GRADIENTS: [[u8; 3]; 4] = [[255, 255, 255], [255, 0, 0], [0, 255, 0], [0, 0, 255]];

/// The two squares of the checkerboard.
const CHECKER: [Pixel; 2] = [rgb(200, 200, 200), rgb(90, 90, 90)];

/// The two colors of the single-pixel lines.
const LINES: [Pixel; 2] = [rgb(255, 255, 255), rgb(0, 0, 0)];

/// The circle.
const CIRCLE: Pixel = rgb(255, 160, 0);

/// The margin between the edge frame and the parts, in points.
const MARGIN_POINTS: f64 = 12.0;

/// The gap between two parts, in points.
const GAP_POINTS: f64 = 8.0;

/// The share of the inner height the bars take.
const BARS_SHARE: f64 = 0.30;

/// The share of the inner height the gradients take.
const GRADIENTS_SHARE: f64 = 0.20;

/// The side of a square of the checkerboard, in points.
const CHECKER_POINTS: f64 = 24.0;

/// The side of the patch of single-pixel lines, in points: two halves, vertical lines on the
/// left, horizontal on the right.
const LINES_POINTS: f64 = 96.0;

/// The radius of the circle, as a share of the shorter side of the image.
const CIRCLE_SHARE: f64 = 0.28;

/// The thickness of the circle, in points.
const CIRCLE_POINTS: f64 = 3.0;

/// The blue of the color field, constant across it.
const FIELD_BLUE: u8 = 128;

/// The lines of the grid of the color field, every so many points.
const GRID_POINTS: f64 = 32.0;

/// The lines of the grid of the color field.
const GRID: Pixel = rgb(255, 255, 255);

/// The background of the view in space, at the top of the image and at its bottom: a dark blue
/// that lightens a little downwards.
const SPACE_TOP: [u8; 3] = [14, 16, 24];
const SPACE_BOTTOM: [u8; 3] = [34, 38, 52];

/// The last value of a channel, as a number to scale.
const CHANNEL_TOP: f64 = 255.0;

/// The patterns the preview shows, one after the other at a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pattern {
    /// The world in space, in perspective, over a plain background (`space.rs`).
    Space,
    /// The test card.
    Card,
    /// A field of colors, red growing to the right and green downwards, under a grid of lines
    /// of one pixel.
    Field,
}

impl Pattern {
    /// The pattern after this one.
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Space => Self::Card,
            Self::Card => Self::Field,
            Self::Field => Self::Space,
        }
    }
}

/// Draws `pattern` over the whole of `canvas`, `scale` pixels to the point.
pub(crate) fn draw(canvas: &mut Canvas, scale: f64, pattern: Pattern) {
    match pattern {
        Pattern::Space => draw_space(canvas),
        Pattern::Card => draw_card(canvas, scale),
        Pattern::Field => draw_field(canvas, scale),
    }
}

/// The pixels of `points` points, at least one.
fn to_pixels(points: f64, scale: f64) -> i64 {
    (points * scale).round().max(1.0) as i64
}

/// The background of the view in space: a gradient from top to bottom, one row at a time.
fn draw_space(canvas: &mut Canvas) {
    let (width, height) = (i64::from(canvas.width()), i64::from(canvas.height()));
    let last_row = (height - 1).max(1) as f64;
    for row in 0..height {
        let level = row as f64 / last_row;
        let channel = |top: u8, bottom: u8| {
            (f64::from(top) + (f64::from(bottom) - f64::from(top)) * level).round() as u8
        };
        let color = rgb(
            channel(SPACE_TOP[0], SPACE_BOTTOM[0]),
            channel(SPACE_TOP[1], SPACE_BOTTOM[1]),
            channel(SPACE_TOP[2], SPACE_BOTTOM[2]),
        );
        canvas.fill(0, row, width, 1, color);
    }
}

/// The color field, its grid and its edge.
fn draw_field(canvas: &mut Canvas, scale: f64) {
    let (width, height) = (i64::from(canvas.width()), i64::from(canvas.height()));
    let last_column = (width - 1).max(1) as f64;
    let last_row = (height - 1).max(1) as f64;
    let step = to_pixels(GRID_POINTS, scale);
    for row in 0..height {
        let green = (row as f64 / last_row * CHANNEL_TOP).round() as u8;
        if row % step == 0 {
            canvas.fill(0, row, width, 1, GRID);
            continue;
        }
        for column in 0..width {
            let color = if column % step == 0 {
                GRID
            } else {
                let red = (column as f64 / last_column * CHANNEL_TOP).round() as u8;
                rgb(red, green, FIELD_BLUE)
            };
            canvas.put(column, row, color);
        }
    }
    canvas.frame(0, 0, width, height, EDGE_PIXELS, EDGE);
}

/// Draws the test card over the whole of `canvas`, `scale` pixels to the point.
fn draw_card(canvas: &mut Canvas, scale: f64) {
    let (width, height) = (i64::from(canvas.width()), i64::from(canvas.height()));
    let points = |value: f64| to_pixels(value, scale);
    canvas.fill(0, 0, width, height, BACKGROUND);

    let margin = points(MARGIN_POINTS);
    let gap = points(GAP_POINTS);
    let inner_width = width - 2 * margin;
    let inner_height = height - 2 * margin;
    if inner_width > 0 && inner_height > 0 {
        let bars_height = (inner_height as f64 * BARS_SHARE) as i64;
        let gradients_height = (inner_height as f64 * GRADIENTS_SHARE) as i64;
        let mut top = margin;
        bars(canvas, margin, top, inner_width, bars_height - gap);
        top += bars_height;
        gradients(canvas, margin, top, inner_width, gradients_height - gap);
        top += gradients_height;
        let rest = margin + inner_height - top;
        checkerboard(
            canvas,
            margin,
            top,
            inner_width,
            rest,
            points(CHECKER_POINTS),
        );
        let side = points(LINES_POINTS).min(rest).min(inner_width);
        lines(
            canvas,
            margin + (inner_width - side) / 2,
            top + (rest - side) / 2,
            side,
        );
    }
    circle(canvas, points(CIRCLE_POINTS));
    canvas.frame(0, 0, width, height, EDGE_PIXELS, EDGE);
}

/// The color bars, of equal widths.
fn bars(canvas: &mut Canvas, x: i64, y: i64, width: i64, height: i64) {
    let count = BARS.len() as i64;
    for (index, color) in BARS.iter().enumerate() {
        let index = index as i64;
        let left = x + width * index / count;
        let right = x + width * (index + 1) / count;
        canvas.fill(left, y, right - left, height, *color);
    }
}

/// The gradients, one strip each, from black to their color.
fn gradients(canvas: &mut Canvas, x: i64, y: i64, width: i64, height: i64) {
    let count = GRADIENTS.len() as i64;
    let last = (width - 1).max(1) as f64;
    for (index, [red, green, blue]) in GRADIENTS.iter().enumerate() {
        let index = index as i64;
        let top = y + height * index / count;
        let bottom = y + height * (index + 1) / count;
        for column in 0..width {
            let level = column as f64 / last;
            let channel = |top_value: u8| (f64::from(top_value) * level).round() as u8;
            let color = rgb(channel(*red), channel(*green), channel(*blue));
            canvas.fill(x + column, top, 1, bottom - top, color);
        }
    }
}

/// The checkerboard, of squares of `side` pixels.
fn checkerboard(canvas: &mut Canvas, x: i64, y: i64, width: i64, height: i64, side: i64) {
    let mut row = 0;
    while row * side < height {
        let mut column = 0;
        while column * side < width {
            let color = CHECKER[((row + column) % 2) as usize];
            let square_width = side.min(width - column * side);
            let square_height = side.min(height - row * side);
            canvas.fill(
                x + column * side,
                y + row * side,
                square_width,
                square_height,
                color,
            );
            column += 1;
        }
        row += 1;
    }
}

/// The square patch of single-pixel lines: vertical on its left half, horizontal on its right.
fn lines(canvas: &mut Canvas, x: i64, y: i64, side: i64) {
    let half = side / 2;
    for column in 0..half {
        canvas.fill(x + column, y, 1, side, LINES[(column % 2) as usize]);
    }
    for row in 0..side {
        canvas.fill(x + half, y + row, side - half, 1, LINES[(row % 2) as usize]);
    }
}

/// The circle at the center of the image, of `thickness` pixels.
fn circle(canvas: &mut Canvas, thickness: i64) {
    let (width, height) = (f64::from(canvas.width()), f64::from(canvas.height()));
    let radius = width.min(height) * CIRCLE_SHARE;
    let (center_x, center_y) = (width / 2.0, height / 2.0);
    let half = thickness as f64 / 2.0;
    let (inner, outer) = ((radius - half).max(0.0), radius + half);
    let top = (center_y - outer).floor().max(0.0) as i64;
    let bottom = (center_y + outer).ceil().min(height) as i64;
    for row in top..bottom {
        let dy = row as f64 + 0.5 - center_y;
        // The columns of the ring on this row: between the outer and the inner circle, each side.
        let outer_half = (outer * outer - dy * dy).max(0.0).sqrt();
        let inner_half = (inner * inner - dy * dy).max(0.0).sqrt();
        for (from, to) in [
            (center_x - outer_half, center_x - inner_half),
            (center_x + inner_half, center_x + outer_half),
        ] {
            let left = from.round() as i64;
            let right = to.round() as i64;
            canvas.fill(left, row, right - left, 1, CIRCLE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pixel at `x`, `y` of `canvas`.
    fn at(canvas: &Canvas, x: u32, y: u32) -> Pixel {
        let index = (y as usize * canvas.width() as usize + x as usize) * 4;
        let bytes = &canvas.bytes()[index..index + 4];
        [bytes[0], bytes[1], bytes[2], bytes[3]]
    }

    #[test]
    fn the_card_has_its_edge_and_its_parts() {
        let mut canvas = Canvas::with_capacity(400 * 300);
        canvas.resize(400, 300);
        draw(&mut canvas, 1.0, Pattern::Card);
        for (x, y) in [(0, 0), (399, 0), (0, 299), (399, 299), (200, 0), (0, 150)] {
            assert_eq!(at(&canvas, x, y), EDGE, "edge at {x}, {y}");
        }
        assert_eq!(at(&canvas, 1, 1), BACKGROUND);
        // The first bar, white, then the last, black, inside the margin.
        assert_eq!(at(&canvas, 14, 14), BARS[0]);
        assert_eq!(at(&canvas, 385, 14), BARS[7]);
    }
}
