//! The chart of a measure followed live: the last samples a caller reads (the time of each image,
//! the memory at each reading), the newest at the end, in a memory of a size set once. One or
//! several series share the samples and one scale from zero: drawn as lines, or as bars stacked
//! from the bottom. A series wears the ink its caller gives it, always the same; a limit is drawn
//! across as a line of its own, so that what passes it shows without reading a number. A sample
//! without a value leaves a gap: never a zero.
//!
//! Where several samples fall in one column of pixels, the column draws the greatest, or the least
//! where that is the worst ([`ChartSpec::least_worst`]): a peak never falls between two columns. The
//! sample under the pointer is given back ([`LiveChart::at`]) and marked, for its caller to say its
//! values in words. Nothing is allocated once it is made.
//!
//! Its scale is read without pointing: a few round values ([`LiveChart::graduations`]) are drawn
//! across it, their words beside it ([`ChartScale`]).
//!
//! [`super::CountCurve`] keeps the whole life of one count and joins its values as it grows: no
//! sample of its own is left to point at.

use super::{Look, Rect, Words, paint};
use crate::canvas::{Canvas, Pixel};
use crate::numbers::{DECIMAL_BASE_F64, HALVES};
use crate::text::{Style, Text};

/// Fixed (structure): the fewest samples a chart keeps, a line needing two.
const FEWEST_SAMPLES: usize = 2;

/// Fixed (structure): the graduations of a chart at most: three at least may be asked
/// (`controls.look.chart_graduations_least`), and the steps between two round numbers leave fewer
/// than two and a half times as many.
pub const GRADUATIONS: usize = 8;

/// Fixed (math): the leading figures of a round number, the greatest first.
const ROUND: [f64; 3] = [5.0, 2.0, 1.0];

/// Fixed (format): the words the scale of a chart keeps room for, so that its chart keeps its width
/// as its values change.
const USUAL_GRADUATION: &str = "0,00\u{a0}ms";

/// How the series of a chart are laid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChartLay {
    /// A line each, over each other.
    #[default]
    Lines,
    /// A bar a sample, the series stacked from the bottom.
    Stacked,
}

/// How the charts lay their values along their height, as a person chose it
/// (`controls.look.chart_*`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChartWays {
    /// The share of the height kept free over the greatest value or the limit, so that the limit is
    /// seen as a line and not as the edge of the box.
    pub headroom: f32,
    /// How far over its limit a rate is drawn, in limits: two images that left together make a rate
    /// of a thousand a second, which would flatten all the others.
    pub rate_over_limit: f32,
    /// The parts of its greatest value a chart has graduations at, at least.
    pub graduations_least: f64,
}

/// How a chart is drawn: what does not come from its samples.
#[derive(Clone, Copy, Debug)]
pub struct ChartSpec<'a> {
    /// How its series are laid.
    pub lay: ChartLay,
    /// The ink of each series, in their order; a series without one wears the muted ink.
    pub inks: &'a [Pixel],
    /// The limit drawn across, and its ink.
    pub limit: Option<(f32, Pixel)>,
    /// Whether the least value is the worst (a rate), which stands for the samples of a column.
    pub least_worst: bool,
    /// How its values lie along its height ([`Look::chart_ways`]).
    pub ways: ChartWays,
    /// The round values drawn across it, as [`LiveChart::graduations`] gives them.
    pub graduations: [Option<f32>; GRADUATIONS],
    /// The sample marked: the one under the pointer.
    pub marked: Option<usize>,
    /// The ground under it.
    pub ground: Pixel,
}

/// The last samples of a measure, kept by the caller, made once.
#[derive(Debug)]
pub struct LiveChart {
    /// The values, a run of `series` a sample; not a number where a sample has none.
    values: Vec<f32>,
    series: usize,
    /// The samples it has room for, the place of the next, and how many it holds.
    room: usize,
    next: usize,
    held: usize,
}

impl LiveChart {
    /// A chart of the last `samples` samples, two at least, of `series` series, one at least.
    pub fn new(samples: usize, series: usize) -> Self {
        let (room, series) = (samples.max(FEWEST_SAMPLES), series.max(1));
        Self {
            values: vec![f32::NAN; room * series],
            series,
            room,
            next: 0,
            held: 0,
        }
    }

    /// The samples it has room for.
    pub fn room(&self) -> usize {
        self.room
    }

    /// The samples it holds.
    pub fn len(&self) -> usize {
        self.held
    }

    /// Whether it holds no sample.
    pub fn is_empty(&self) -> bool {
        self.held == 0
    }

    /// Adds a sample: a value a series, none where it has none (nor for one that is no number).
    /// The oldest gives its place once all are taken. No allocation.
    pub fn push(&mut self, sample: &[Option<f32>]) {
        let first = self.next * self.series;
        for (series, place) in self.values[first..first + self.series]
            .iter_mut()
            .enumerate()
        {
            let value = sample.get(series).copied().flatten();
            *place = value.filter(|value| value.is_finite()).unwrap_or(f32::NAN);
        }
        self.next = (self.next + 1) % self.room;
        self.held = (self.held + 1).min(self.room);
    }

    /// The value of the series `series` in the sample `sample` (0: the oldest held), if it has one.
    pub fn value(&self, sample: usize, series: usize) -> Option<f32> {
        if sample >= self.held || series >= self.series {
            return None;
        }
        let place = (self.next + self.room - self.held + sample) % self.room;
        Some(self.values[place * self.series + series]).filter(|value| !value.is_nan())
    }

    /// What the sample `sample` reaches when its series are laid as `lay`.
    fn reach(&self, sample: usize, lay: ChartLay) -> Option<f32> {
        let values = (0..self.series).filter_map(|series| self.value(sample, series));
        match lay {
            ChartLay::Lines => values.reduce(f32::max),
            ChartLay::Stacked => values.reduce(|sum, value| sum + value.max(0.0)),
        }
    }

    /// The greatest value its samples reach, or its limit over them; of a rate, never past
    /// what its ways admit over its limit.
    fn greatest(&self, spec: &ChartSpec<'_>) -> f32 {
        let limit = spec.limit.map_or(0.0, |(limit, _)| limit);
        let greatest = (0..self.held)
            .filter_map(|sample| self.reach(sample, spec.lay))
            .fold(limit, f32::max);
        if spec.least_worst && limit > 0.0 {
            greatest.min(limit * spec.ways.rate_over_limit)
        } else {
            greatest
        }
    }

    /// How its values lie in a box at `rect`, drawn as `spec` says.
    fn scale(&self, rect: Rect, spec: &ChartSpec<'_>) -> Scale {
        Scale {
            rect,
            top: (self.greatest(spec) * (1.0 + spec.ways.headroom)).max(f32::MIN_POSITIVE),
        }
    }

    /// The round values along its scale, drawn as `spec` says, the least first: two at least, none of
    /// a chart that shows nothing. They are round in the unit they are written in, the next one being
    /// `thousand` times greater (1000, or 1024 for a size).
    pub fn graduations(&self, spec: &ChartSpec<'_>, thousand: f64) -> [Option<f32>; GRADUATIONS] {
        let greatest = f64::from(self.greatest(spec));
        if greatest <= 0.0 {
            return [None; GRADUATIONS];
        }
        // The greatest power of `base` within `value`: its exponent is far within an i32.
        let power = |value: f64, base: f64| base.powi(value.log(base).floor() as i32);
        let most = greatest / spec.ways.graduations_least;
        let unit = power(greatest, thousand);
        let share = most / unit;
        let ten = power(share, DECIMAL_BASE_F64);
        let step = ROUND
            .into_iter()
            .map(|figure| figure * ten)
            .find(|round| *round <= share)
            .unwrap_or(ten)
            * unit;
        std::array::from_fn(|at| {
            // A rank of a few units, and a value within the scale: its f32 is far below a pixel off.
            let value = step * (at + 1) as f64;
            (value <= greatest).then_some(value as f32)
        })
    }

    /// The columns of the sample `sample` in a box at `rect`: its first and the one past its last,
    /// one at least. The newest sample ends the box, whatever the count held.
    fn columns(&self, rect: Rect, sample: usize) -> (i64, i64) {
        // Counts of samples and of pixels: far below 2⁵³, exact, and back within an i64.
        let slot = |at: usize| {
            let share = at as f64 / self.room as f64;
            // Down, as `at` reads the column back.
            rect.x + (rect.w as f64 * share).floor() as i64
        };
        let place = self.room - self.held + sample;
        let from = slot(place);
        (from, slot(place + 1).max(from + 1))
    }

    /// The sample under the column `x` in a box at `rect`; none where it holds none.
    pub fn at(&self, rect: Rect, x: i64) -> Option<usize> {
        if rect.w <= 0 || x < rect.x || x >= rect.right() {
            return None;
        }
        // Within the box: a share of the samples, below their count.
        let place = ((x - rect.x) as f64 / rect.w as f64 * self.room as f64) as usize;
        place.min(self.room - 1).checked_sub(self.room - self.held)
    }

    /// Draws it in its box at `rect`: its ground, its series, its limit over them, the sample
    /// marked. Nothing outside the box, no allocation.
    pub fn draw(&self, canvas: &mut Canvas, look: &Look, rect: Rect, spec: &ChartSpec<'_>) {
        if rect.w <= 0 || rect.h <= 0 {
            return;
        }
        let before = paint::clip(canvas, rect);
        canvas.fill(rect.x, rect.y, rect.w, rect.h, spec.ground);
        if let Some(sample) = spec.marked.filter(|sample| *sample < self.held) {
            let (from, to) = self.columns(rect, sample);
            canvas.fill(from, rect.y, to - from, rect.h, look.elevated);
        }
        let scale = self.scale(rect, spec);
        for value in spec.graduations.into_iter().flatten() {
            let row = scale.row(value);
            canvas.fill(rect.x, row, rect.w, look.edge.max(1), look.border);
        }
        match spec.lay {
            ChartLay::Lines => {
                for series in 0..self.series {
                    self.line(canvas, look, &scale, (series, spec));
                }
            }
            ChartLay::Stacked => {
                for sample in 0..self.held {
                    self.stack(canvas, look, &scale, (sample, spec));
                }
            }
        }
        if let Some((limit, ink)) = spec.limit {
            canvas.fill(rect.x, scale.row(limit), rect.w, look.edge.max(1), ink);
        }
        canvas.restore(before);
    }

    /// Draws the series `series` of `spec` as a line, broken where a sample has no value.
    fn line(
        &self,
        canvas: &mut Canvas,
        look: &Look,
        scale: &Scale,
        (series, spec): (usize, &ChartSpec<'_>),
    ) {
        let ink = ink_of(look, spec, series);
        let thick = look.curve.1.clamp(1, scale.rect.h);
        let mut before: Option<i64> = None;
        let mut sample = 0;
        while sample < self.held {
            let (from, mut to) = self.columns(scale.rect, sample);
            let mut value = self.value(sample, series);
            sample += 1;
            // The samples of the same column: the worst stands for them.
            while sample < self.held && self.columns(scale.rect, sample).0 == from {
                value = match (value, self.value(sample, series)) {
                    (Some(one), Some(other)) if spec.least_worst => Some(one.min(other)),
                    (Some(one), Some(other)) => Some(one.max(other)),
                    (one, other) => one.or(other),
                };
                to = self.columns(scale.rect, sample).1;
                sample += 1;
            }
            let Some(value) = value else {
                before = None;
                continue;
            };
            let row = scale.row(value).min(scale.rect.bottom() - thick);
            // The step from the sample before, then the level of this one.
            let last = before.unwrap_or(row);
            let (high, low) = (row.min(last), row.max(last));
            canvas.fill(from, high, thick, low - high + thick, ink);
            canvas.fill(from, row, to - from, thick, ink);
            before = Some(row);
        }
    }

    /// Draws the sample `sample` as a bar, its series stacked in their order from the bottom, a gap
    /// of the ground beside it where it is wide enough.
    fn stack(
        &self,
        canvas: &mut Canvas,
        look: &Look,
        scale: &Scale,
        (sample, spec): (usize, &ChartSpec<'_>),
    ) {
        let (from, to) = self.columns(scale.rect, sample);
        let gap = look.edge.max(1);
        let wide = to - from;
        let wide = if wide > gap * HALVES {
            wide - gap
        } else {
            wide
        };
        let (mut sum, mut foot) = (0.0_f32, scale.rect.bottom());
        for series in 0..self.series {
            let Some(value) = self.value(sample, series) else {
                continue;
            };
            sum += value.max(0.0);
            let row = scale.row(sum);
            if row < foot {
                canvas.fill(from, row, wide, foot - row, ink_of(look, spec, series));
                foot = row;
            }
        }
    }
}

/// The ink of the series `series` of `spec`.
fn ink_of(look: &Look, spec: &ChartSpec<'_>, series: usize) -> Pixel {
    spec.inks.get(series).copied().unwrap_or(look.muted)
}

/// The box of a chart and the value at its top.
struct Scale {
    rect: Rect,
    top: f32,
}

impl Scale {
    /// The row of `value`, within the box: zero at its bottom.
    fn row(&self, value: f32) -> i64 {
        let share = f64::from((value / self.top).clamp(0.0, 1.0));
        // A share of the height of the box, in pixels: within an i64.
        self.rect.bottom() - (self.rect.h as f64 * share).round() as i64
    }
}

/// The scale of a chart in words, before it: each round value drawn across it, on its line.
pub struct ChartScale;

impl ChartScale {
    /// Parts `rect` between the words of a scale, `words`, and its chart.
    pub fn parts((text, look): (&Text, &Look), rect: Rect, words: &[String]) -> (Rect, Rect) {
        let wide = |words: &str| text.width(Style::Mini, words);
        let widest = words
            .iter()
            .map(|words| wide(words))
            .fold(wide(USUAL_GRADUATION), i64::max);
        let band = (widest + look.gap).min(rect.w);
        let chart = Rect::new(rect.x + band, rect.y, rect.w - band, rect.h);
        (Rect { w: band, ..rect }, chart)
    }

    /// Writes `words`, those of the graduations of `spec` in their order, in `band`, beside `chart`
    /// drawn as `spec` says over the same height.
    pub fn draw(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        band: Rect,
        (chart, spec): (&LiveChart, &ChartSpec<'_>),
        words: &[String],
    ) {
        let scale = chart.scale(band, spec);
        let height = text.line_height(Style::Mini);
        let lowest = (band.bottom() - height).max(band.y);
        for (value, words) in spec.graduations.iter().zip(words) {
            if let Some(value) = value {
                // In the middle of its line, within the height of the chart.
                let y = (scale.row(*value) - height / HALVES).clamp(band.y, lowest);
                let at = (band.right() - look.gap, y, height);
                Words::write_right(canvas, text, at, (Style::Mini, look.muted), words);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ChartLay, ChartScale, ChartSpec, ChartWays, GRADUATIONS, LiveChart};
    use crate::canvas::{Canvas, Pixel, rgb};
    use crate::widgets::Rect;
    use crate::widgets::test_kit::{filled_canvas, look, text_with};

    const GROUND: Pixel = rgb(0, 0, 0);
    const ONE: Pixel = rgb(0xff, 0, 0);
    const OTHER: Pixel = rgb(0, 0xff, 0);
    const LIMIT: Pixel = rgb(0, 0, 0xff);
    const BOX: Rect = Rect {
        x: 10,
        y: 10,
        w: 40,
        h: 100,
    };

    fn spec(lay: ChartLay, inks: &[Pixel]) -> ChartSpec<'_> {
        ChartSpec {
            lay,
            inks,
            limit: None,
            least_worst: false,
            ways: look(1.0).chart_ways,
            graduations: [None; GRADUATIONS],
            marked: None,
            ground: GROUND,
        }
    }

    fn drawn(chart: &LiveChart, spec: &ChartSpec<'_>) -> Canvas {
        let mut canvas = filled_canvas(60, 120, rgb(9, 9, 9));
        chart.draw(&mut canvas, &look(1.0), BOX, spec);
        canvas
    }

    /// The rows of the box where the column `x` wears `ink`.
    fn rows_of(canvas: &Canvas, x: i64, ink: Pixel) -> Vec<i64> {
        (0..120)
            .filter(|y| canvas.pixel(x, *y) == Some(ink))
            .collect()
    }

    /// The oldest sample gives its place, and one without a value has none. Fault to see failing:
    /// a zero where nothing was measured.
    #[test]
    fn it_keeps_the_last_samples_and_no_value_is_never_zero() {
        let mut chart = LiveChart::new(3, 2);
        assert!(chart.is_empty());
        for value in [1.0, 2.0, 3.0] {
            chart.push(&[Some(value), None]);
        }
        chart.push(&[Some(f32::INFINITY), Some(4.0)]);
        assert_eq!((chart.len(), chart.room()), (3, 3));
        assert_eq!(chart.value(0, 0), Some(2.0));
        assert_eq!(chart.value(0, 1), None);
        assert_eq!((chart.value(2, 0), chart.value(2, 1)), (None, Some(4.0)));
    }

    /// The newest sample ends the box, and the pointer finds the sample drawn under it. Fault to
    /// see failing: the samples laid from the start of the box.
    #[test]
    fn the_pointer_finds_the_sample_drawn_under_it() {
        let mut chart = LiveChart::new(4, 1);
        chart.push(&[Some(1.0)]);
        chart.push(&[Some(5.0)]);
        assert_eq!(chart.at(BOX, BOX.x), None, "nothing measured there");
        assert_eq!(chart.at(BOX, BOX.x + 20), Some(0));
        assert_eq!(chart.at(BOX, BOX.right() - 1), Some(1));
        assert_eq!(chart.at(BOX, BOX.right()), None);
    }

    /// A peak among more samples than columns is drawn, and a gap breaks the line. Fault to see
    /// failing: the last sample of a column drawn for all.
    #[test]
    fn a_peak_is_never_lost_and_a_gap_breaks_the_line() {
        let mut chart = LiveChart::new(400, 1);
        for at in 0..400 {
            let value = match at {
                101 => Some(100.0),
                300..=309 => None,
                _ => Some(10.0),
            };
            chart.push(&[value]);
        }
        let canvas = drawn(&chart, &spec(ChartLay::Lines, &[ONE]));
        let top = rows_of(&canvas, BOX.x + 10, ONE)[0];
        assert!(top < BOX.y + 15, "the peak reaches the top: {top}");
        assert!(rows_of(&canvas, BOX.x + 30, ONE).is_empty(), "the gap");
        assert!(!rows_of(&canvas, BOX.x + 32, ONE).is_empty());
    }

    /// Of a rate, the least is the worst: a drop among more samples than columns is drawn. Fault to see
    /// failing: a slow image hidden by the fast ones beside it.
    #[test]
    fn a_drop_of_a_rate_is_never_lost() {
        let mut chart = LiveChart::new(400, 1);
        for at in 0..400 {
            chart.push(&[Some(if at == 101 { 10.0 } else { 100.0 })]);
        }
        let inks = [ONE];
        let rate = ChartSpec {
            least_worst: true,
            ..spec(ChartLay::Lines, &inks)
        };
        let bottom = |spec| {
            let rows = rows_of(&drawn(&chart, spec), BOX.x + 10, ONE);
            rows.last().copied().unwrap_or_default()
        };
        assert!(bottom(&rate) > BOX.bottom() - 15, "{}", bottom(&rate));
        assert!(bottom(&spec(ChartLay::Lines, &inks)) < BOX.y + 30);
        // Two images that left together: a rate far over the screen flattens no other.
        chart.push(&[Some(1000.0)]);
        let bound = ChartSpec {
            limit: Some((100.0, LIMIT)),
            ..rate
        };
        assert_eq!(Some(chart.greatest(&bound)), Some(200.0));
    }

    /// The series are stacked from the bottom, and the limit is drawn over them. Fault to see
    /// failing: each series drawn from zero.
    #[test]
    fn bars_stack_from_the_bottom_under_the_limit() {
        let mut chart = LiveChart::new(2, 2);
        chart.push(&[Some(4.0), Some(4.0)]);
        chart.push(&[Some(4.0), Some(4.0)]);
        let inks = [ONE, OTHER];
        let canvas = drawn(
            &chart,
            &ChartSpec {
                limit: Some((6.0, LIMIT)),
                ..spec(ChartLay::Stacked, &inks)
            },
        );
        let (one, other) = (
            rows_of(&canvas, BOX.x + 5, ONE),
            rows_of(&canvas, BOX.x + 5, OTHER),
        );
        assert_eq!(one.last(), Some(&(BOX.bottom() - 1)));
        assert!(other.last() < one.first());
        assert!(one.len().abs_diff(other.len()) <= 3, "the same height");
        let limit = rows_of(&canvas, BOX.x + 5, LIMIT);
        assert!(limit.first() > other.first() && limit.last() < one.first());
    }

    /// The scale is read in round values, two at least, never past the greatest value, round in the
    /// unit of a size too; each is drawn across the chart and written on its line. Fault to see
    /// failing: a curve whose height says nothing until it is pointed.
    #[test]
    fn a_scale_is_read_in_round_values() {
        let of = |greatest: f32, limit: Option<f32>, thousand: f64| {
            let mut chart = LiveChart::new(4, 1);
            chart.push(&[Some(greatest)]);
            let spec = ChartSpec {
                limit: limit.map(|limit| (limit, LIMIT)),
                ..spec(ChartLay::Lines, &[ONE])
            };
            let values = chart.graduations(&spec, thousand);
            values.into_iter().flatten().collect::<Vec<f32>>()
        };
        assert_eq!(of(41.0, Some(60.0), 1000.0), [20.0, 40.0, 60.0]);
        assert_eq!(of(120.0, None, 1000.0), [50.0, 100.0]);
        assert_eq!(of(45.0, Some(8.3), 1000.0), [20.0, 40.0]);
        let mib = 1024.0 * 1024.0;
        assert_eq!(
            of(734.0 * mib, None, 1024.0),
            [200.0 * mib, 400.0 * mib, 600.0 * mib]
        );
        // A size past the thousand is round in the greater unit: « 1,0 Go » is one.
        assert_eq!(of(1434.0 * mib, None, 1024.0), [512.0 * mib, 1024.0 * mib]);
        // As a person chose them: three at least, a rate cut at its limit, no room over the chart.
        let mut chart = LiveChart::new(4, 1);
        chart.push(&[Some(100.0)]);
        let usual = spec(ChartLay::Lines, &[ONE]);
        let chosen = ChartSpec {
            limit: Some((60.0, LIMIT)),
            least_worst: true,
            ways: ChartWays {
                headroom: 0.0,
                rate_over_limit: 1.0,
                graduations_least: 3.0,
            },
            ..usual
        };
        let values: Vec<f32> = chart
            .graduations(&chosen, 1000.0)
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(values, [20.0, 40.0, 60.0]);
        assert_eq!(chart.scale(BOX, &chosen).top, 60.0);
        let none = LiveChart::new(4, 1).graduations(&spec(ChartLay::Lines, &[ONE]), 1000.0);
        assert_eq!(none, [None; GRADUATIONS]);

        let mut chart = LiveChart::new(4, 1);
        chart.push(&[Some(60.0)]);
        let mut spec = spec(ChartLay::Lines, &[ONE]);
        spec.graduations[0] = Some(40.0);
        let look = look(1.0);
        let line = rows_of(&drawn(&chart, &spec), BOX.x + 5, look.border);
        assert_eq!(
            line.len(),
            1,
            "drawn across, where nothing was measured too"
        );
        let text = text_with(1.0, &crate::settings::TextValues::default());
        let words = [String::from("40")];
        let (band, plot) = ChartScale::parts((&text, &look), Rect { w: 200, ..BOX }, &words);
        assert_eq!((band.right(), plot.right()), (plot.x, BOX.x + 200));
        let mut canvas = filled_canvas(220, 120, GROUND);
        ChartScale::draw(&mut canvas, (&text, &look), band, (&chart, &spec), &words);
        let written: Vec<i64> = (0..120)
            .filter(|y| (band.x..band.right()).any(|x| canvas.pixel(x, *y) != Some(GROUND)))
            .collect();
        let (Some(first), Some(last)) = (written.first(), written.last()) else {
            panic!("its words are written");
        };
        assert!(
            (*first..=*last).contains(&line[0]),
            "{first} {last} {line:?}"
        );
    }

    /// Nothing is drawn out of its box, and drawing and adding allocate nothing.
    #[test]
    fn it_stays_in_its_box_and_allocates_nothing() {
        let mut chart = LiveChart::new(16, 2);
        let mut canvas = filled_canvas(60, 120, OTHER);
        let inks = [ONE, ONE];
        let look = look(1.0);
        let counted = allocation_counter::measure(|| {
            for at in 0..40_u8 {
                chart.push(&[Some(f32::from(at)), Some(3.0)]);
            }
            for lay in [ChartLay::Lines, ChartLay::Stacked] {
                chart.draw(&mut canvas, &look, BOX, &spec(lay, &inks));
            }
        });
        assert_eq!(counted.count_total, 0);
        for y in 0..120 {
            for x in 0..60 {
                let inside = x >= BOX.x && x < BOX.right() && y >= BOX.y && y < BOX.bottom();
                assert_eq!(canvas.pixel(x, y) == Some(OTHER), !inside, "{x} {y}");
            }
        }
    }
}
