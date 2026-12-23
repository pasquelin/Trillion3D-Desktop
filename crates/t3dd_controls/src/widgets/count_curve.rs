//! The curve of a count over time: the values a caller reads, one after another (the steps
//! played, the wakes, the allocations of a test scene, read live), kept over the whole life of the
//! pane in a memory of a size set once (`controls.look.curve_values` places), and drawn as a line
//! in the accent over the surface of a control, from the first value at the start of the box to
//! the newest at the end of the line, the line of zero in the edges' colour when it lies within the
//! curve's height. (`011-affichage-a-l-ecran-et-latence`, A1.2 H, « sur la durée du volet »;
//! docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, amendment 15.)
//!
//! Each place keeps the first, the least, the greatest and the last of the values it gathers.
//! While there is room, each value read takes a place of its own. When every place is taken, the
//! places are joined two by two (the first of the first, the least and the greatest of both, the
//! last of the second), so that half of them hold the whole duration again, and each place gathers
//! twice as many values from then on: the whole duration stays in the same memory, with no
//! allocation, ever, once the curve is made, and no peak is lost. The height spans from zero (or
//! the lowest value, if below) to the highest value kept. Across, the places are spread evenly
//! over the box. Each place draws the span from its least to its greatest, joined from the last of
//! the place before to its first (the method M4, which keeps a line drawn at that width exactly as
//! drawn from every value); where several places fall in one column of pixels, the column draws
//! the union of their spans: a peak never falls between two columns. Where they are fewer than
//! the columns, the line joins them straight. The curve is drawn within its box, whatever the
//! values.

use super::{Look, Rect, paint};
use crate::canvas::Canvas;
use crate::numbers::{HALF_WIDE, HALVES, HALVES_U16, TWICE_USIZE, centred_in};

/// Fixed (structure): the fewest places a curve keeps, a line needing two.
const FEWEST_PLACES: usize = 2;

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

/// The values a place gathers: the first, the least, the greatest, the last.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Place {
    first: f64,
    least: f64,
    greatest: f64,
    last: f64,
}

impl Place {
    /// A place of one value.
    const fn of(value: f64) -> Self {
        Self {
            first: value,
            least: value,
            greatest: value,
            last: value,
        }
    }

    /// It with `value`, read after the values it gathers.
    fn with(self, value: f64) -> Self {
        Self {
            least: self.least.min(value),
            greatest: self.greatest.max(value),
            last: value,
            ..self
        }
    }

    /// It joined with `after`, the place that follows it.
    fn joined(self, after: Self) -> Self {
        Self {
            first: self.first,
            least: self.least.min(after.least),
            greatest: self.greatest.max(after.greatest),
            last: after.last,
        }
    }
}

/// The curve of a count, kept by the caller with what it reads, made once.
#[derive(Debug)]
pub struct CountCurve {
    /// The places, the oldest first; their storage the most it keeps, taken once.
    places: Vec<Place>,
    /// The places taken, at most the storage's.
    held: usize,
    /// The values each full place gathers: one, doubled at each joining of the places.
    span: u64,
    /// The values the last place taken gathers so far.
    filled: u64,
    /// The values read so far, each one a change to draw.
    read: u64,
    /// The rows of the last columns of the line, as many as it is thick: the ring the line is
    /// thickened across through, reserved at its making for the thickness of the look it is made
    /// with; grows only for a thicker line than that (another density, a setting changed).
    spans: Vec<(i64, i64)>,
    /// What it was last drawn as.
    drawn: Option<Drawn>,
}

impl CountCurve {
    /// A curve of `most` places, at least two, drawn with a line of `line` pixels: the look's
    /// `curve` (the settings `controls.look.curve_values` and `controls.look.curve_line`). Its
    /// storage is taken here, once: drawn with that line or a thinner one, it never allocates.
    pub fn new((most, line): (usize, i64)) -> Self {
        // A thickness is a count of pixels: below one, one.
        let thickness = usize::try_from(line).unwrap_or(1).max(1);
        Self {
            places: vec![Place::default(); most.max(FEWEST_PLACES)],
            held: 0,
            span: 1,
            filled: 0,
            read: 0,
            spans: vec![(0, 0); thickness],
            drawn: None,
        }
    }

    /// Adds `value`, read now: in the last place while it gathers fewer values than a place does,
    /// else in a place of its own, the places joined two by two first when all are taken. A value
    /// that is not a number, or infinite, is not a count: it is left out. No allocation.
    pub fn push(&mut self, value: f64) {
        if !value.is_finite() {
            return;
        }
        if self.held == self.places.len() && self.filled >= self.span {
            self.join_pairs();
        }
        if self.held > 0 && self.filled < self.span {
            let last = &mut self.places[self.held - 1];
            *last = last.with(value);
            self.filled += 1;
        } else {
            self.places[self.held] = Place::of(value);
            self.held += 1;
            self.filled = 1;
        }
        self.read = self.read.wrapping_add(1);
    }

    /// Joins the places two by two, the oldest first, in place: half of them then hold the whole
    /// duration, each full one gathering twice the values. The last place, alone when they are
    /// odd, keeps the values it gathered.
    fn join_pairs(&mut self) {
        let held = self.held;
        let kept = held.div_ceil(TWICE_USIZE);
        for at in 0..kept {
            let first = self.places[at * TWICE_USIZE];
            self.places[at] = match self.places[..held].get(at * TWICE_USIZE + 1) {
                Some(after) => first.joined(*after),
                None => first,
            };
        }
        let lone = !held.is_multiple_of(TWICE_USIZE);
        self.filled = if lone {
            self.span
        } else {
            self.span.saturating_mul(u64::from(HALVES_U16))
        };
        self.span = self.span.saturating_mul(u64::from(HALVES_U16));
        self.held = kept;
    }

    /// Forgets every value: the curve is empty, each place gathering one value again.
    pub fn clear(&mut self) {
        self.held = 0;
        self.span = 1;
        self.filled = 0;
        self.read = self.read.wrapping_add(1);
    }

    /// The places taken, the oldest first.
    fn taken(&self) -> &[Place] {
        &self.places[..self.held]
    }

    /// The lowest and the highest of its height: zero, or the lowest value if below; the highest
    /// value, or zero if all are below.
    fn range(&self) -> (f64, f64) {
        self.taken()
            .iter()
            .fold((0.0f64, 0.0f64), |(low, high), place| {
                (low.min(place.least), high.max(place.greatest))
            })
    }

    /// The column of the place `at` (0: the first) in a box at `rect`: the places it can hold
    /// spread evenly from the start of the box to its end.
    fn column_of(&self, rect: Rect, at: usize) -> f64 {
        // Counts of places (at most 65 536) and places in pixels, far below 2⁵³: exact in an f64.
        let last = (self.places.len() - 1) as f64;
        let across = (rect.w - 1).max(0) as f64;
        rect.x as f64 + across * at as f64 / last
    }

    /// Gives `segment` each straight piece of the line in a box at `rect` with a line of `line`
    /// pixels, in order: from the last value of a place to the first of the next, then the span
    /// of each place, from its least to its greatest, at its column.
    fn segments(&self, (rect, line): (Rect, i64), mut segment: impl FnMut((f64, f64), (f64, f64))) {
        let range = self.range();
        let row = |value: f64| row_of(value, (rect, line), range);
        let mut before: Option<(f64, f64)> = None;
        for (at, place) in self.taken().iter().enumerate() {
            let x = self.column_of(rect, at);
            if let Some(before) = before {
                segment(before, (x, row(place.first)));
            }
            segment((x, row(place.least)), (x, row(place.greatest)));
            before = Some((x, row(place.last)));
        }
    }

    /// Where the newest value lies in a box at `rect`, in whole pixels: the end of the line.
    #[cfg(test)]
    fn newest_at(&self, look: &Look, rect: Rect) -> Option<(i64, i64)> {
        let newest = self.taken().last()?.last;
        let x = self.column_of(rect, self.held - 1);
        let y = row_of(newest, (rect, line_in(look, rect)), self.range());
        // A place within the box, in pixels: within an i64.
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
    /// line of its values in the accent, nothing outside the box. No allocation with the line it
    /// was made for or a thinner one; a thicker one grows its ring once.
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
            // A row of the box (`row_of` keeps it there), in pixels: within an i64.
            let zero = row_of(0.0, (rect, line), range).round() as i64;
            canvas.fill(rect.x, zero, rect.w, look.edge, look.border);
        }
        // Every place of the ring read is written first in this drawing: what it held is let be.
        let thick_line = line.max(1);
        let mut spans = std::mem::take(&mut self.spans);
        // `thick_line` is at least one, a count of pixels that a usize holds.
        spans.resize(usize::try_from(thick_line).unwrap_or(1), (0, 0));
        let mut thick = Thick {
            spans: &mut spans,
            line: thick_line,
            first: None,
            last: 0,
            columns: (rect.x, rect.right()),
        };
        let mut column: Option<Column> = None;
        self.segments((rect, line), |from, to| {
            walk_segment(from, to, |x, rows| {
                if let Some(open) = column.as_mut().filter(|open| open.x == x) {
                    open.rows = (open.rows.0.min(rows.0), open.rows.1.max(rows.1));
                } else if let Some(done) = column.replace(Column { x, rows }) {
                    thick.push(canvas, look, done);
                }
            });
        });
        if let Some(open) = column {
            thick.push(canvas, look, open);
        }
        thick.finish(canvas, look);
        self.spans = spans;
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
    // Rows and heights in pixels, far below 2⁵³: exact in an f64.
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
    // Columns of the box (`column_of` keeps them there), in pixels: within an i64, and each
    // column back in an f64 below, exact far below 2⁵³.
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

/// The line thickened across: each column of the curve covers the `line` columns of pixels centred
/// on it; each column of pixels is filled once, over the union of the rows of the columns of the
/// curve that cover it (their least top and greatest bottom, sliding along a ring as thick as the
/// line). The columns of the curve come in order, with no gap.
struct Thick<'a> {
    /// The rows of the last columns of the curve, each at its column modulo the thickness.
    spans: &'a mut [(i64, i64)],
    /// The thickness of the line, in pixels, at least one.
    line: i64,
    /// The first column of the curve, once one came.
    first: Option<i64>,
    /// The last column of the curve that came.
    last: i64,
    /// The columns of pixels of the box, its first and the one past its last: no other is
    /// computed.
    columns: (i64, i64),
}

impl Thick<'_> {
    /// The first column of pixels the column of the curve `x` covers.
    fn start(&self, x: i64) -> i64 {
        centred_in(x, 1, self.line)
    }

    /// Takes the column `column` of the curve, its rows thickened down by the line, then fills the
    /// column of pixels no column of the curve after it can reach any more.
    fn push(&mut self, canvas: &mut Canvas, look: &Look, column: Column) {
        // Rows of the box (`row_of` keeps them there), in pixels: within an i64.
        let top = column.rows.0.round() as i64 - (self.line - 1) / HALVES;
        let bottom = column.rows.1.round() as i64 + self.line / HALVES;
        // A remainder by the thickness, at least one: in [0, line), a place of the ring.
        let at = column.x.rem_euclid(self.line) as usize;
        self.spans[at] = (top, bottom);
        self.first.get_or_insert(column.x);
        self.last = column.x;
        self.fill(canvas, look, self.start(column.x));
    }

    /// Fills the columns of pixels the last columns of the curve still reach, past the last.
    fn finish(&mut self, canvas: &mut Canvas, look: &Look) {
        if self.first.is_some() {
            let start = self.start(self.last);
            for pixel in start + 1..(start + self.line).min(self.columns.1) {
                self.fill(canvas, look, pixel);
            }
        }
    }

    /// Fills the column of pixels `pixel`: the union of the rows of the columns of the curve that
    /// cover it, once.
    fn fill(&self, canvas: &mut Canvas, look: &Look, pixel: i64) {
        let Some(first) = self.first else {
            return;
        };
        if !(self.columns.0..self.columns.1).contains(&pixel) {
            return;
        }
        // The columns of the curve whose line covers it.
        let reach = pixel - self.start(pixel);
        let reached = pixel + reach;
        let highest = reached.min(self.last);
        let lowest = (reached - self.line + 1).max(first);
        let rows = (lowest..=highest)
            // A remainder by the thickness, at least one: in [0, line), a place of the ring.
            .map(|x| self.spans[x.rem_euclid(self.line) as usize])
            .reduce(|(top, bottom), (up, down)| (top.min(up), bottom.max(down)));
        if let Some((top, bottom)) = rows {
            canvas.fill(pixel, top, 1, bottom - top + 1, look.accent);
        }
    }
}

#[cfg(test)]
// Every `as` of these tests converts a small count, size, place or test value (pixels, places,
// channels below a few thousands, shares of a thousand): within the type it goes to, and exact in
// a float.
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

    /// Every value read is kept: a place each while there is room, then the places joined two by
    /// two, each keeping the first, least, greatest and last of its values, in the same memory;
    /// a value that is not a number is left out.
    #[test]
    fn every_value_is_kept_in_places_joined_two_by_two() {
        let mut curve = CountCurve::new((4, 1));
        assert_eq!(curve.held, 0);
        for value in [1.0, 2.0, f64::NAN, 3.0, 4.0, 5.0, f64::INFINITY] {
            curve.push(value);
        }
        // Four places full, a fifth value: joined into two places of two, then a third of one.
        let places: Vec<(f64, f64, f64, f64)> = curve
            .taken()
            .iter()
            .map(|place| (place.first, place.least, place.greatest, place.last))
            .collect();
        assert_eq!(
            places,
            [
                (1.0, 1.0, 2.0, 2.0),
                (3.0, 3.0, 4.0, 4.0),
                (5.0, 5.0, 5.0, 5.0)
            ]
        );
        curve.push(0.5);
        assert_eq!(
            curve.taken()[2].least,
            0.5,
            "the place of 5 gathers two values now"
        );
        assert_eq!(curve.places.len(), 4, "the same memory");
        assert_eq!(curve.range(), (0.0, 5.0));
        assert_eq!(CountCurve::new((0, 1)).places.len(), 2, "at least two");
        curve.clear();
        assert!(curve.taken().is_empty());
    }

    /// A peak read long ago stays on the curve after the places have been joined many times, and
    /// the curve spans the whole duration: its first value at the start of the box.
    #[test]
    fn an_old_peak_stays_after_many_joinings() {
        let look = look(1.0);
        let rect = Rect::new(0, 0, 64, 30);
        let mut curve = CountCurve::new((16, 1));
        curve.push(1.0);
        curve.push(100.0);
        for _ in 0..5_000 {
            curve.push(1.0);
        }
        assert!(curve.span >= 256, "joined many times: {}", curve.span);
        let mut canvas = filled_canvas(64, 30, rgb(0, 0, 0));
        curve.draw(&mut canvas, &look, rect);
        assert_eq!(curve.range(), (0.0, 100.0), "the peak kept");
        assert!(
            lit_rows(&canvas, rect, 0, look.accent).contains(&0),
            "the peak, at the start, at the top"
        );
        let after = curve.held / 2;
        let middle = curve.column_of(rect, after).floor() as i64;
        assert!(
            !lit_rows(&canvas, rect, middle, look.accent).contains(&0),
            "the values after it, low"
        );
    }

    /// The line ends at the newest value: a value higher than any before lifts its end to the
    /// top, a value of zero brings it to the bottom, each a column further on; with every place
    /// taken, at the end of the box.
    #[test]
    fn the_curve_follows_the_newest_value() {
        let look = look(1.0);
        let rect = Rect::new(10, 10, 100, 50);
        let mut canvas = filled_canvas(120, 70, rgb(0, 0, 0));
        let mut curve = CountCurve::new((6, 1));
        for value in [3.0, 4.0, 2.0, 5.0] {
            curve.push(value);
        }
        curve.push(9.0);
        curve.draw(&mut canvas, &look, rect);
        let Some((at, row)) = curve.newest_at(&look, rect) else {
            panic!("a newest value");
        };
        assert_eq!(row, rect.y);
        assert!(
            lit_rows(&canvas, rect, at, look.accent).contains(&rect.y),
            "the newest, the highest, at the top"
        );
        curve.push(0.0);
        curve.draw(&mut canvas, &look, rect);
        let (end, bottom) = (rect.right() - 1, rect.bottom() - 1);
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
                let mut curve = CountCurve::new((128, look.curve.1));
                for value in values {
                    curve.push(*value);
                }
                let mut canvas = filled_canvas(80, 40, ground);
                curve.draw(&mut canvas, &look, rect);
                assert_eq!(touched_outside(&canvas, rect, ground), 0, "{values:?}");
                let Some((end, _)) = curve.newest_at(&look, rect) else {
                    panic!("{values:?}: a newest value");
                };
                assert!(
                    !lit_rows(&canvas, rect, end, look.accent).is_empty(),
                    "{values:?}: the newest drawn"
                );
            }
        }
    }

    /// The line drawn as blocks, as before the line was thickened column by column: each column of
    /// the curve a block as wide and as high as the line makes it, laid over the others.
    fn drawn_as_blocks(
        curve: &CountCurve,
        canvas: &mut Canvas,
        look: &crate::widgets::Look,
        rect: Rect,
    ) {
        let before = super::paint::clip(canvas, rect);
        canvas.fill(rect.x, rect.y, rect.w, rect.h, look.surface);
        let line = super::line_in(look, rect);
        let range = curve.range();
        if range.0 < 0.0 {
            let zero = super::row_of(0.0, (rect, line), range).round() as i64;
            canvas.fill(rect.x, zero, rect.w, look.edge, look.border);
        }
        let mut columns: Vec<(i64, (f64, f64))> = Vec::new();
        curve.segments((rect, line), |from, to| {
            super::walk_segment(from, to, |x, rows| match columns.last_mut() {
                Some((at, open)) if *at == x => {
                    *open = (open.0.min(rows.0), open.1.max(rows.1));
                }
                _ => columns.push((x, rows)),
            });
        });
        for (x, rows) in columns {
            let top = rows.0.round() as i64 - (line - 1).max(0) / 2;
            let bottom = rows.1.round() as i64 + line / 2;
            let left = crate::numbers::centred_in(x, 1, line);
            canvas.fill(left, top, line.max(1), bottom - top + 1, look.accent);
        }
        canvas.restore(before);
    }

    /// Thickened column by column, each column of pixels filled once, the line is the same as
    /// the blocks laid over each other gave, at every thickness, for peaks, slopes and few values.
    #[test]
    fn a_thick_line_filled_once_by_column_is_the_line_of_the_blocks() {
        for line in 1..=7 {
            let look = crate::widgets::Look {
                curve: (64, line),
                ..look(1.0)
            };
            let rect = Rect::new(3, 2, 90, 40);
            for values in [
                &[0.0, 10.0, 0.0, 10.0][..],
                &[1.0, 1.0, 1.0, 50.0, 1.0, -8.0, 3.0, 3.0, 30.0, 0.0],
                &[7.0],
            ] {
                let mut curve =
                    CountCurve::new((if values.len() > 5 { 64 } else { 4 }, look.curve.1));
                for value in values {
                    curve.push(*value);
                }
                let mut once = filled_canvas(96, 44, rgb(0, 0, 0));
                curve.draw(&mut once, &look, rect);
                let mut blocks = filled_canvas(96, 44, rgb(0, 0, 0));
                drawn_as_blocks(&curve, &mut blocks, &look, rect);
                let differ: Vec<(i64, i64)> = (0..44)
                    .flat_map(|y| (0..96).map(move |x| (x, y)))
                    .filter(|(x, y)| once.pixel(*x, *y) != blocks.pixel(*x, *y))
                    .take(12)
                    .collect();
                assert!(
                    once.bytes() == blocks.bytes(),
                    "line {line}, {values:?} {differ:?}"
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
        let mut curve = CountCurve::new((100, look.curve.1));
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
        let mut curve = CountCurve::new((1_000, look.curve.1));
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
        let mut curve = CountCurve::new((4, 1));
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

    /// A value read, and the curve drawn, from its first drawing on, allocate nothing; a curve
    /// unchanged is not stale, a value read or another box makes it so.
    #[test]
    fn a_value_read_and_drawn_allocates_nothing_and_an_unchanged_curve_is_not_drawn_again() {
        let look = crate::widgets::Look {
            curve: (crate::theme::CURVE_VALUES as usize, 3),
            ..look(2.0)
        };
        let rect = Rect::new(0, 0, 400, 120);
        let mut canvas = filled_canvas(400, 120, rgb(0, 0, 0));
        let mut curve = CountCurve::new(look.curve);
        assert!(curve.stale(&look, rect), "never drawn");
        let first = allocation_counter::measure(|| {
            curve.push(5.0);
            curve.draw(&mut canvas, &look, rect);
        });
        assert_eq!(first.count_total, 0, "the first drawing: {first:?}");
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
