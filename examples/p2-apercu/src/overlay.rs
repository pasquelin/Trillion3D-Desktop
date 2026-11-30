//! What is drawn over the pattern at every image: a square that moves by a fixed step per image
//! (its smoothness shows the regularity of the images), the graph of the time of the last images
//! with the line of the period of the screen, the marks the clicks left, and a cross that follows
//! the mouse. Its storage is fixed: nothing is allocated per image.

use std::fmt::Write as _;

use crate::canvas::{Canvas, Pixel, rgb};
use crate::font;
use crate::panel::Rect;

/// The images the graph shows, the newest on the right.
pub(crate) const GRAPH_IMAGES: usize = 240;

/// The height of the graph, in points.
const GRAPH_POINTS: f64 = 110.0;

/// The width of a bar of the graph at most, in points.
const BAR_POINTS: f64 = 3.0;

/// The margin between the edge of the image and the graph, in points.
const MARGIN_POINTS: f64 = 12.0;

/// The periods of the screen the height of the graph spans at least.
const GRAPH_PERIODS: f32 = 3.0;

/// The periods of the screen the height of the graph spans at most: a longer time is cut.
const MAX_GRAPH_PERIODS: f32 = 60.0;

/// The side of a dot of the labels of the graph, in points.
const LABEL_DOT_POINTS: f64 = 1.0;

/// The room reserved for a label of the graph, in bytes.
const LABEL_BYTES: usize = 32;

/// The labels of the graph.
const LABEL: Pixel = rgb(200, 200, 200);

/// An image whose time passes this many periods of the screen is late: its bar turns red.
const LATE_PERIODS: f32 = 1.5;

/// The background of the graph.
const GRAPH_BACKGROUND: Pixel = rgb(16, 16, 20);

/// The frame of the graph.
const GRAPH_FRAME: Pixel = rgb(150, 150, 150);

/// A bar of an image on time.
const ON_TIME: Pixel = rgb(60, 210, 90);

/// A bar of a late image.
const LATE: Pixel = rgb(240, 60, 50);

/// The line of one period of the screen.
const PERIOD_LINE: Pixel = rgb(0, 220, 255);

/// The line of two periods of the screen.
const TWO_PERIODS_LINE: Pixel = rgb(0, 110, 130);

/// The side of the moving square, in points.
const MOVER_POINTS: f64 = 40.0;

/// The step of the moving square at each image, in points.
const MOVER_STEP_POINTS: f64 = 8.0;

/// The gap between the moving square and the graph, in points.
const MOVER_GAP_POINTS: f64 = 10.0;

/// The moving square.
const MOVER: Pixel = rgb(255, 255, 255);

/// The outline of the moving square.
const MOVER_OUTLINE: Pixel = rgb(0, 0, 0);

/// The half length of an arm of the cross of the mouse, in points.
const CROSS_POINTS: f64 = 14.0;

/// The thickness of the cross of the mouse, in points.
const CROSS_THICKNESS_POINTS: f64 = 1.0;

/// The cross of the mouse.
pub(crate) const CROSS: Pixel = rgb(0, 255, 255);

/// The marks the clicks leave, the oldest replaced past this count.
const MAX_MARKS: usize = 64;

/// The side of a mark, in points.
const MARK_POINTS: f64 = 10.0;

/// A mark.
pub(crate) const MARK: Pixel = rgb(255, 0, 200);

/// The outline of a mark.
const MARK_OUTLINE: Pixel = rgb(0, 0, 0);

/// The live elements, and what they remember.
#[derive(Debug)]
pub(crate) struct Overlay {
    /// The times of the last images, in milliseconds, a ring.
    times_ms: [f32; GRAPH_IMAGES],
    /// Where the next time goes in the ring.
    next_time: usize,
    /// The times recorded, up to the ring's length.
    recorded: usize,
    /// The images drawn: the position of the moving square.
    images: u64,
    /// The mouse, in pixels of the image, if over the window.
    cursor: Option<(i64, i64)>,
    /// The marks, in pixels of the image, a ring.
    marks: [(i64, i64); MAX_MARKS],
    /// Where the next mark goes in the ring.
    next_mark: usize,
    /// The marks left, up to the ring's length.
    mark_count: usize,
    /// The labels of the graph: one period, two periods, its top; written again only when the
    /// period or the scale changes, in their reserved room.
    labels: [String; 3],
    /// The period and the top the labels were written for, in milliseconds.
    labeled: (f32, f32),
}

impl Overlay {
    /// Nothing recorded yet.
    pub(crate) fn new() -> Self {
        Self {
            times_ms: [0.0; GRAPH_IMAGES],
            next_time: 0,
            recorded: 0,
            images: 0,
            cursor: None,
            marks: [(0, 0); MAX_MARKS],
            next_mark: 0,
            mark_count: 0,
            labels: [
                String::with_capacity(LABEL_BYTES),
                String::with_capacity(LABEL_BYTES),
                String::with_capacity(LABEL_BYTES),
            ],
            labeled: (0.0, 0.0),
        }
    }

    /// Records the time of an image, in milliseconds.
    pub(crate) fn record_time(&mut self, milliseconds: f32) {
        self.times_ms[self.next_time] = milliseconds;
        self.next_time = (self.next_time + 1) % GRAPH_IMAGES;
        self.recorded = (self.recorded + 1).min(GRAPH_IMAGES);
    }

    /// The mouse moved to `x`, `y` pixels of the image, or left the window.
    pub(crate) fn set_cursor(&mut self, position: Option<(f64, f64)>) {
        self.cursor = position.map(|(x, y)| (x.round() as i64, y.round() as i64));
    }

    /// Leaves a mark where the mouse is, if over the window.
    pub(crate) fn mark(&mut self) {
        if let Some(position) = self.cursor {
            self.marks[self.next_mark] = position;
            self.next_mark = (self.next_mark + 1) % MAX_MARKS;
            self.mark_count = (self.mark_count + 1).min(MAX_MARKS);
        }
    }

    /// The marks the clicks left, up to [`MAX_MARKS`].
    pub(crate) fn marks(&self) -> usize {
        self.mark_count
    }

    /// Whether the cross of the mouse is drawn.
    pub(crate) fn has_cursor(&self) -> bool {
        self.cursor.is_some()
    }

    /// Draws the live elements over `canvas`, `scale` pixels to the point; the period of the
    /// screen, `period_ms`, sets the scale of the graph. Everything keeps to `area`, the view,
    /// which the other zones of the window do not cover. Moves the square by one step.
    pub(crate) fn draw(&mut self, canvas: &mut Canvas, scale: f64, period_ms: f32, area: Rect) {
        let pixels = |points: f64| (points * scale).round().max(1.0) as i64;
        let (left, top) = (area.x.max(0), area.y.max(0));
        let right = area.right().min(i64::from(canvas.width()));
        let bottom = area.bottom().min(i64::from(canvas.height()));
        let (width, height) = ((right - left).max(0), (bottom - top).max(0));
        let margin = pixels(MARGIN_POINTS);

        // The graph, at the bottom left.
        let bar = pixels(BAR_POINTS)
            .min((width - 2 * margin) / GRAPH_IMAGES as i64)
            .max(1);
        let graph_width = bar * GRAPH_IMAGES as i64;
        let graph_height = pixels(GRAPH_POINTS).min(height / 3);
        let graph_left = left + margin;
        let graph_top = bottom - margin - graph_height;
        self.draw_graph(
            canvas,
            (graph_left, graph_top, graph_width, graph_height),
            bar,
            period_ms,
            pixels(LABEL_DOT_POINTS),
        );

        // The moving square, above the graph, one step per image, across the image.
        let side = pixels(MOVER_POINTS);
        let track = (width - 2 * margin - side).max(1);
        let travelled = (self.images as i64).wrapping_mul(pixels(MOVER_STEP_POINTS));
        let x = left + margin + travelled.rem_euclid(track);
        let y = graph_top - pixels(MOVER_GAP_POINTS) - side;
        canvas.fill(x, y, side, side, MOVER);
        canvas.frame(x, y, side, side, 1, MOVER_OUTLINE);
        self.images = self.images.wrapping_add(1);

        // The marks of the clicks.
        let mark = pixels(MARK_POINTS);
        for &(mark_x, mark_y) in &self.marks[..self.mark_count] {
            // A mark left where another zone now is stays under it.
            let (mark_left, mark_top) = (mark_x - mark / 2, mark_y - mark / 2);
            if mark_left < left
                || mark_top < top
                || mark_left + mark > right
                || mark_top + mark > bottom
            {
                continue;
            }
            canvas.fill(mark_left, mark_top, mark, mark, MARK);
            canvas.frame(mark_left, mark_top, mark, mark, 1, MARK_OUTLINE);
        }

        // The cross of the mouse, on top.
        if let Some((cursor_x, cursor_y)) = self.cursor {
            let arm = pixels(CROSS_POINTS);
            let thickness = pixels(CROSS_THICKNESS_POINTS);
            // Its arms stop at the edges of the view: never over a button.
            if (left..right).contains(&cursor_x) && (top..bottom).contains(&cursor_y) {
                let (arm_left, arm_top) = ((cursor_x - arm).max(left), (cursor_y - arm).max(top));
                let arm_right = (cursor_x + arm + 1).min(right);
                let arm_bottom = (cursor_y + arm + 1).min(bottom);
                canvas.fill(arm_left, cursor_y, arm_right - arm_left, thickness, CROSS);
                canvas.fill(cursor_x, arm_top, thickness, arm_bottom - arm_top, CROSS);
            }
        }
    }

    /// The graph in the rectangle `left`, `top`, `width`, `height`: a bar of `bar` pixels per
    /// image, its height its time, the lines of one and two periods of the screen, and their
    /// labels in dots of `dot` pixels.
    fn draw_graph(
        &mut self,
        canvas: &mut Canvas,
        (left, top, width, height): (i64, i64, i64, i64),
        bar: i64,
        period_ms: f32,
        dot: i64,
    ) {
        canvas.fill(left, top, width, height, GRAPH_BACKGROUND);
        // The height spans whole periods: three at least, more when an image of the graph took
        // longer, so that a heavy world shows what it costs.
        let longest = self.times_ms[..self.recorded]
            .iter()
            .copied()
            .fold(0.0_f32, f32::max);
        let periods = (longest / period_ms)
            .ceil()
            .clamp(GRAPH_PERIODS, MAX_GRAPH_PERIODS);
        let span_ms = period_ms * periods;
        if self.labeled != (period_ms, span_ms) {
            self.labeled = (period_ms, span_ms);
            for (label, milliseconds) in
                self.labels
                    .iter_mut()
                    .zip([period_ms, 2.0 * period_ms, span_ms])
            {
                label.clear();
                let _ = write!(label, "{milliseconds:.1} MS");
            }
        }
        let to_height = |milliseconds: f32| {
            ((milliseconds / span_ms).clamp(0.0, 1.0) * height as f32).round() as i64
        };
        // Oldest first, the newest at the right edge.
        let first_slot = GRAPH_IMAGES - self.recorded;
        for age in 0..self.recorded {
            let index = (self.next_time + GRAPH_IMAGES - self.recorded + age) % GRAPH_IMAGES;
            let time = self.times_ms[index];
            let color = if time > period_ms * LATE_PERIODS {
                LATE
            } else {
                ON_TIME
            };
            let bar_height = to_height(time).max(1);
            let x = left + (first_slot + age) as i64 * bar;
            canvas.fill(x, top + height - bar_height, bar, bar_height, color);
        }
        let label_height = font::GLYPH_HEIGHT * dot;
        for (index, (periods, color)) in [(1.0, PERIOD_LINE), (2.0, TWO_PERIODS_LINE)]
            .into_iter()
            .enumerate()
        {
            let y = top + height - to_height(period_ms * periods);
            canvas.fill(left, y, width, 1, color);
            let label = &self.labels[index];
            let x = left + width - (font::width_in_dots(label) + 1) * dot;
            font::draw(canvas, x, y - label_height - dot, dot, LABEL, label);
        }
        let top_label = &self.labels[2];
        let x = left + width - (font::width_in_dots(top_label) + 1) * dot;
        font::draw(canvas, x, top + dot, dot, LABEL, top_label);
        canvas.frame(left - 1, top - 1, width + 2, height + 2, 1, GRAPH_FRAME);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The area from the top left corner, `width` by `height` pixels.
    pub(crate) fn whole(width: u32, height: u32) -> Rect {
        Rect {
            x: 0,
            y: 0,
            width: i64::from(width),
            height: i64::from(height),
        }
    }

    #[test]
    fn rings_keep_their_newest() {
        let mut overlay = Overlay::new();
        for image in 0..(GRAPH_IMAGES + 5) {
            overlay.record_time(image as f32);
        }
        assert_eq!(overlay.recorded, GRAPH_IMAGES);
        // The newest is just before the next place.
        let newest = (overlay.next_time + GRAPH_IMAGES - 1) % GRAPH_IMAGES;
        assert_eq!(overlay.times_ms[newest], (GRAPH_IMAGES + 4) as f32);
        overlay.mark();
        assert_eq!(overlay.mark_count, 0, "no mark without the mouse");
        overlay.set_cursor(Some((3.4, 7.6)));
        overlay.mark();
        assert_eq!(overlay.marks[0], (3, 8));
    }

    #[test]
    fn drawing_stays_inside_any_size() {
        let mut overlay = Overlay::new();
        overlay.record_time(8.0);
        overlay.record_time(40.0);
        overlay.set_cursor(Some((0.0, 0.0)));
        overlay.mark();
        for (width, height) in [(1, 1), (7, 3), (640, 400)] {
            let mut canvas = Canvas::with_capacity(640 * 400);
            canvas.resize(width, height);
            overlay.draw(&mut canvas, 2.0, 8.3, whole(width, height));
        }
    }

    #[test]
    fn the_live_elements_keep_to_the_free_width() {
        let mut overlay = Overlay::new();
        overlay.record_time(8.0);
        // A mark left where the panel now is, and the mouse just left of the panel.
        overlay.set_cursor(Some((400.0, 200.0)));
        overlay.mark();
        overlay.set_cursor(Some((295.0, 200.0)));
        let mut canvas = Canvas::with_capacity(640 * 400);
        canvas.resize(640, 400);
        overlay.draw(&mut canvas, 1.0, 8.3, whole(300, 400));
        for x in 300..640 {
            for y in 0..400 {
                assert_eq!(canvas.pixel(x, y), Some(Pixel::default()), "{x}, {y}");
            }
        }
    }
}
