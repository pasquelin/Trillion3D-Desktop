//! The curve of a count over time: the values a caller reads, one after another (the steps
//! played, the wakes, the allocations of a test scene, read live), kept in a ring of a size set
//! once (`controls.look.curve_values`), the oldest forgotten past it, and drawn as a line in the
//! accent over the surface of a control, the newest value at its end, the line of zero in the
//! edges' colour when it lies within the curve's height. (docs/design/mires.md, amendment 1,
//! A1.2 H; docs/design/editeur.md, amendment 15.)
//!
//! A value read is written in place: no allocation, ever, once the curve is made. The height
//! spans from zero (or the lowest value, if below) to the highest value kept. Across, the values
//! are spread evenly from the start of the box (the oldest the ring can hold) to its end (the
//! newest). Where several fall in one column of pixels, the column draws the span from their
//! lowest to their highest together with the line from the column before (the first, least,
//! greatest and last value of each column, which keep a line drawn at that width exactly as
//! drawn from every value): a peak never falls between two columns. Where they are fewer than the
//! columns, the line joins them straight. The curve is drawn within its box, whatever the values.

use super::{Look, Rect, paint};
use crate::canvas::Canvas;
use crate::numbers::{HALF_WIDE, HALVES, centred_in};

/// Fixed (structure): the fewest values a curve keeps, a line needing two.
const FEWEST_VALUES: usize = 2;

/// What a curve was last drawn as: drawn again only when one of them changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Drawn {
    rect: Rect,
    /// The values read so far, when it was drawn.
    read: u64,
    /// The thickness of its line.
    line: i64,
}

/// The span of rows a column of the curve draws, gathered while its values are walked.
#[derive(Clone, Copy, Debug)]
struct Column {
    /// The column, in pixels.
    x: i64,
    /// Its highest row (the least `y`) and its lowest, in pixels.
    rows: (f64, f64),
}

/// The curve of a count, kept by the caller with what it reads, made once.
#[derive(Debug)]
pub struct CountCurve {
    /// The ring of the values, its storage the most it keeps.
    values: Vec<f64>,
    /// Where the next value is written.
    next: usize,
    /// The values held, at most the storage's.
    held: usize,
    /// The values read so far, each one a change to draw.
    read: u64,
    /// What it was last drawn as.
    drawn: Option<Drawn>,
}

impl CountCurve {
    /// A curve that keeps `most` values (`look.curve.0`, the setting `controls.look.curve_values`),
    /// at least two. Its storage is taken here, once.
    pub fn new(most: usize) -> Self {
        Self {
            values: vec![0.0; most.max(FEWEST_VALUES)],
            next: 0,
            held: 0,
            read: 0,
            drawn: None,
        }
    }

    /// Adds `value`, read now, the oldest forgotten if the ring is full. A value that is not a
    /// number, or infinite, is not a count: it is left out. No allocation.
    pub fn push(&mut self, value: f64) {
        if !value.is_finite() {
            return;
        }
        let most = self.values.len();
        self.values[self.next] = value;
        self.next = (self.next + 1) % most;
        self.held = (self.held + 1).min(most);
        self.read = self.read.wrapping_add(1);
    }

    /// Forgets every value: the curve is empty.
    pub fn clear(&mut self) {
        self.next = 0;
        self.held = 0;
        self.read = self.read.wrapping_add(1);
    }

    /// The values it holds, the oldest first: the two runs of the ring, with no remainder taken for each value.
    fn oldest_first(&self) -> impl Iterator<Item = f64> + '_ {
        let (newer, older) = self.values.split_at(self.next);
        older
            .iter()
            .chain(newer)
            .skip(self.values.len() - self.held)
            .copied()
    }

    /// The lowest and the highest of its height: zero, or the lowest value if below; the highest
    /// value, or zero if all are below.
    fn range(&self) -> (f64, f64) {
        self.oldest_first()
            .fold((0.0f64, 0.0f64), |(low, high), value| {
                (low.min(value), high.max(value))
            })
    }

    /// The column of the place `slot` of the ring (0: the oldest it can hold) in a box at `rect`.
    fn column_of(&self, rect: Rect, slot: usize) -> f64 {
        let last = (self.values.len() - 1) as f64;
        let across = (rect.w - 1).max(0) as f64;
        rect.x as f64 + across * slot as f64 / last
    }

    /// Where the newest value lies in a box at `rect`, in whole pixels: the end of the line.
    #[cfg(test)]
    fn newest_at(&self, look: &Look, rect: Rect) -> Option<(i64, i64)> {
        let newest = self.oldest_first().last()?;
        let x = self.column_of(rect, self.values.len() - 1);
        let y = row_of(newest, (rect, line_in(look, rect)), self.range());
        Some((x.floor() as i64, y.round() as i64))
    }

    /// Whether it must be drawn again at `rect`: a value read or the values cleared, another
    /// rectangle or another thickness of line, since it was last drawn.
    pub fn stale(&self, look: &Look, rect: Rect) -> bool {
        self.drawn != Some(self.key(look, rect))
    }

    /// What it would be drawn as at `rect`.
    fn key(&self, look: &Look, rect: Rect) -> Drawn {
        Drawn {
            rect,
            read: self.read,
            line: look.curve.1,
        }
    }

    /// Draws the curve in its box at `rect`: the surface of a control, the line of zero, then the
    /// line of its values in the accent, nothing outside the box. No allocation.
    pub fn draw(&mut self, canvas: &mut Canvas, look: &Look, rect: Rect) {
        self.drawn = Some(self.key(look, rect));
        if rect.w <= 0 || rect.h <= 0 {
            return;
        }
        let before = paint::clip(canvas, rect);
        canvas.fill(rect.x, rect.y, rect.w, rect.h, look.surface);
        let line = line_in(look, rect);
        let range = self.range();
        if range.0 < 0.0 {
            // Zero lies within the height: its line.
            let zero = row_of(0.0, (rect, line), range).round() as i64;
            canvas.fill(rect.x, zero, rect.w, look.edge, look.border);
        }
        let mut column: Option<Column> = None;
        let mut before_point: Option<(f64, f64)> = None;
        let first_slot = self.values.len() - self.held;
        for (slot, value) in (first_slot..).zip(self.oldest_first()) {
            let point = (
                self.column_of(rect, slot),
                row_of(value, (rect, line), range),
            );
            walk_segment(before_point.unwrap_or(point), point, |x, rows| {
                if let Some(open) = column.as_mut().filter(|open| open.x == x) {
                    open.rows = (open.rows.0.min(rows.0), open.rows.1.max(rows.1));
                } else if let Some(done) = column.replace(Column { x, rows }) {
                    draw_column(canvas, look, done, line);
                }
            });
            before_point = Some(point);
        }
        if let Some(open) = column {
            draw_column(canvas, look, open, line);
        }
        canvas.restore(before);
    }
}

/// The thickness of the line in a box at `rect`: the look's, never thicker than the box.
fn line_in(look: &Look, rect: Rect) -> i64 {
    look.curve.1.min(rect.h)
}

/// The row of `value` in a box at `rect` with a line of `line` pixels, for a curve whose height
/// spans `low` to `high`: the middle of the line, kept so that the whole line lies in the box
/// (its rows from the middle less half the line less one, rounded down, to the middle plus half
/// the line, rounded down).
fn row_of(value: f64, (rect, line): (Rect, i64), (low, high): (f64, f64)) -> f64 {
    let room = (rect.h - line).max(0) as f64;
    let top = (rect.y + (line - 1).max(0) / HALVES) as f64;
    // Halved before their difference, which two finite values then never overflow.
    let span = high * HALF_WIDE - low * HALF_WIDE;
    let share = if span > 0.0 {
        ((value * HALF_WIDE - low * HALF_WIDE) / span).clamp(0.0, 1.0)
    } else {
        0.0
    };
    top + room * (1.0 - share)
}

/// Gives `column` each column of pixels the straight line from `from` to `to` crosses (their
/// columns in order, `to` at or after `from`), with the rows it spans in that column.
fn walk_segment(from: (f64, f64), to: (f64, f64), mut column: impl FnMut(i64, (f64, f64))) {
    let (first, last) = (from.0.floor() as i64, to.0.floor() as i64);
    let across = to.0 - from.0;
    let row_at = |x: f64| from.1 + (to.1 - from.1) * ((x - from.0) / across).clamp(0.0, 1.0);
    for x in first..=last {
        let (a, b) = if across > 0.0 {
            (
                row_at((x as f64).max(from.0)),
                row_at(((x + 1) as f64).min(to.0).max(from.0)),
            )
        } else {
            (from.1, to.1)
        };
        column(x, (a.min(b), a.max(b)));
    }
}

/// Draws a column of the curve: the rows it spans, thickened by the line down and across (the
/// line's columns centred on it, cut to the box by the clip).
fn draw_column(canvas: &mut Canvas, look: &Look, column: Column, line: i64) {
    let top = column.rows.0.round() as i64 - (line - 1).max(0) / HALVES;
    let bottom = column.rows.1.round() as i64 + line / HALVES;
    canvas.fill(
        centred_in(column.x, 1, line),
        top,
        line.max(1),
        bottom - top + 1,
        look.accent,
    );
}

#[cfg(test)]
mod tests {
    use super::CountCurve;
    use crate::canvas::{Canvas, rgb};
    use crate::widgets::Rect;
    use crate::widgets::test_kit::{count_of, filled_canvas, look};

    /// The pixels of `canvas` outside `rect` that are not `ground`.
    fn touched_outside(canvas: &Canvas, rect: Rect, ground: crate::canvas::Pixel) -> usize {
        let (w, h) = (i64::from(canvas.width()), i64::from(canvas.height()));
        (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .filter(|(x, y)| !rect.contains((*x as f32, *y as f32)))
            .filter(|(x, y)| canvas.pixel(*x, *y) != Some(ground))
            .count()
    }

    /// The rows of the column `x` of `canvas` in `rect` that are the accent.
    fn lit_rows(canvas: &Canvas, rect: Rect, x: i64, accent: crate::canvas::Pixel) -> Vec<i64> {
        (rect.y..rect.bottom())
            .filter(|y| canvas.pixel(x, *y) == Some(accent))
            .collect()
    }

    /// The ring keeps its most values, the newest last, the oldest forgotten; a value that is not
    /// a number is left out.
    #[test]
    fn the_ring_keeps_its_most_values_the_newest_last() {
        let mut curve = CountCurve::new(4);
        assert_eq!(curve.held, 0);
        for value in [1.0, 2.0, f64::NAN, 3.0, 4.0, 5.0, f64::INFINITY] {
            curve.push(value);
        }
        assert_eq!(curve.held, 4);
        assert_eq!(curve.values.len(), 4);
        assert_eq!(
            curve.oldest_first().collect::<Vec<_>>(),
            [2.0, 3.0, 4.0, 5.0]
        );
        assert_eq!(curve.range(), (0.0, 5.0));
        assert_eq!(CountCurve::new(0).values.len(), 2, "at least two");
        curve.clear();
        assert_eq!(curve.oldest_first().count(), 0);
    }

    /// The line ends at the end of the box, at the row of the newest value: a value higher than
    /// any before lifts it to the top, a value of zero brings it to the bottom.
    #[test]
    fn the_curve_follows_the_newest_value() {
        let look = look(1.0);
        let rect = Rect::new(10, 10, 100, 50);
        let mut canvas = filled_canvas(120, 70, rgb(0, 0, 0));
        let mut curve = CountCurve::new(look.curve.0);
        for value in [3.0, 4.0, 2.0, 5.0] {
            curve.push(value);
        }
        curve.push(9.0);
        curve.draw(&mut canvas, &look, rect);
        let end = rect.right() - 1;
        assert_eq!(curve.newest_at(&look, rect), Some((end, rect.y)));
        assert!(
            lit_rows(&canvas, rect, end, look.accent).contains(&rect.y),
            "the newest, the highest, at the top"
        );
        curve.push(0.0);
        curve.draw(&mut canvas, &look, rect);
        let bottom = rect.bottom() - 1;
        assert_eq!(curve.newest_at(&look, rect), Some((end, bottom)));
        assert!(lit_rows(&canvas, rect, end, look.accent).contains(&bottom));
    }

    /// Whatever its values, large, negative, alone or many, the curve stays in its box, and every
    /// column the values reach is drawn.
    #[test]
    fn the_curve_holds_in_its_box() {
        let ground = rgb(1, 2, 3);
        for scale in [1.0, 2.0] {
            let look = look(scale);
            let rect = Rect::new(7, 5, 61, 23);
            for values in [
                &[5.0][..],
                &[0.0, 0.0],
                &[-4.0, 7.0, 1e300, -1e300, 3.0],
                &[2.0; 300],
            ] {
                let mut curve = CountCurve::new(128);
                for value in values {
                    curve.push(*value);
                }
                let mut canvas = filled_canvas(80, 40, ground);
                curve.draw(&mut canvas, &look, rect);
                assert_eq!(touched_outside(&canvas, rect, ground), 0, "{values:?}");
                let end = rect.right() - 1;
                assert!(
                    !lit_rows(&canvas, rect, end, look.accent).is_empty(),
                    "{values:?}: the newest drawn"
                );
            }
        }
    }

    /// A thick line is as thick across as down: a peak lights as many columns at the top as the
    /// line is thick; in a box lower than the line, the line fills the box and nothing past it.
    #[test]
    fn a_thick_line_is_thick_across_and_held_by_a_low_box() {
        let ground = rgb(0, 0, 0);
        let look = crate::widgets::Look {
            curve: (100, 4),
            ..look(1.0)
        };
        let rect = Rect::new(0, 0, 100, 20);
        let mut curve = CountCurve::new(100);
        for at in 0..100 {
            curve.push(if at == 50 { 10.0 } else { 0.0 });
        }
        let mut canvas = filled_canvas(100, 20, ground);
        curve.draw(&mut canvas, &look, rect);
        let top = (0..100)
            .filter(|x| canvas.pixel(*x, 0) == Some(look.accent))
            .count();
        assert!(top >= 4, "{top} columns at the top");
        let low = Rect::new(5, 5, 30, 2);
        let mut canvas = filled_canvas(40, 12, ground);
        curve.draw(&mut canvas, &look, low);
        assert_eq!(touched_outside(&canvas, low, ground), 0);
        assert_eq!(count_of(&canvas, look.accent), 60, "the box filled");
    }

    /// Many more values than columns: a single peak among them still shows, its column reaching
    /// the top, and the line has no gap between two columns.
    #[test]
    fn a_peak_between_two_columns_is_never_lost() {
        let look = look(1.0);
        let rect = Rect::new(0, 0, 50, 40);
        let mut curve = CountCurve::new(1_000);
        for at in 0..1_000 {
            curve.push(if at == 517 { 100.0 } else { 1.0 });
        }
        let mut canvas = filled_canvas(50, 40, rgb(0, 0, 0));
        curve.draw(&mut canvas, &look, rect);
        let tops = (0..50)
            .filter(|x| lit_rows(&canvas, rect, *x, look.accent).contains(&0))
            .count();
        assert!(tops >= 1, "the peak shows");
        for x in 0..50 {
            assert!(
                !lit_rows(&canvas, rect, x, look.accent).is_empty(),
                "column {x} drawn"
            );
        }
    }

    /// Fewer values than columns: the line joins them, every column between drawn.
    #[test]
    fn few_values_are_joined_by_a_line() {
        let look = look(1.0);
        let rect = Rect::new(0, 0, 90, 30);
        let mut curve = CountCurve::new(4);
        for value in [0.0, 10.0, 0.0, 10.0] {
            curve.push(value);
        }
        let mut canvas = filled_canvas(90, 30, rgb(0, 0, 0));
        curve.draw(&mut canvas, &look, rect);
        for x in 0..90 {
            assert!(
                !lit_rows(&canvas, rect, x, look.accent).is_empty(),
                "column {x} drawn"
            );
        }
        assert!(count_of(&canvas, look.accent) > 90, "slopes drawn whole");
    }

    /// A value read, and the curve drawn again, allocate nothing; a curve unchanged is not stale,
    /// a value read or another box makes it so.
    #[test]
    fn a_value_read_and_drawn_allocates_nothing_and_an_unchanged_curve_is_not_drawn_again() {
        let look = look(2.0);
        let rect = Rect::new(0, 0, 400, 120);
        let mut canvas = filled_canvas(400, 120, rgb(0, 0, 0));
        let mut curve = CountCurve::new(look.curve.0);
        assert!(curve.stale(&look, rect), "never drawn");
        curve.draw(&mut canvas, &look, rect);
        assert!(!curve.stale(&look, rect));
        let counted = allocation_counter::measure(|| {
            for at in 0..3_000 {
                curve.push(f64::from(at % 97) - 20.0);
                if at % 100 == 0 {
                    curve.draw(&mut canvas, &look, rect);
                }
            }
            curve.draw(&mut canvas, &look, rect);
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        assert!(!curve.stale(&look, rect));
        curve.push(1.0);
        assert!(curve.stale(&look, rect), "a value read");
        curve.draw(&mut canvas, &look, rect);
        assert!(curve.stale(&look, Rect::new(0, 0, 399, 120)), "another box");
    }
}
