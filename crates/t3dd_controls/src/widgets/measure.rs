//! What shows a measure read live, and how it stands. [`MeasureLine`]: a line of a panel, its name,
//! its value at its end and the mark of its state. [`MeasurePill`]: the same at a glance, a small
//! card over a view, with the curve of its last samples and the button that puts it away; its
//! caller moves it, [`MeasurePill::place`] keeping it within the view and off what lies there.
//!
//! A state is never said by a color alone: each has its glyph ([`MeasureState::glyph`]). A value
//! that has no state shows none. Nothing is allocated.

use super::{ButtonState, ChartSpec, Glyph, LiveChart, Look, Rect, ToolButton, ToolHost, Toolbar};
use super::{Words, paint};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::numbers::{TWICE, centred_in};
use crate::text::{Style, Text};

/// Fixed (format): the widest words a pill keeps room for, its figures one width: what it reads
/// changes without moving it.
const WIDEST_TIME: &str = "999,9\u{a0}ms";

/// Fixed (structure): the heights of a control the curve of a pill is wide.
const CURVE_CONTROLS: i64 = 2;

/// How a measure stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeasureState {
    /// Within what is wanted.
    Good,
    /// Near its bound.
    Watch,
    /// Past its bound.
    Bad,
}

impl MeasureState {
    /// The glyph that says it without its color: a sign no button wears, never the cross that closes.
    pub const fn glyph(self) -> Icon {
        match self {
            Self::Good => Icon::Check,
            Self::Watch => Icon::Alert,
            Self::Bad => Icon::Wrong,
        }
    }

    /// Its ink, `good` that of a success.
    pub const fn ink(self, look: &Look, good: Pixel) -> Pixel {
        match self {
            Self::Good => good,
            Self::Watch => look.warning,
            Self::Bad => look.danger,
        }
    }
}

/// The line of a measure in a panel.
#[derive(Clone, Copy, Debug)]
pub struct MeasureLine<'a> {
    /// Its name.
    pub name: &'a str,
    /// Its value, its unit with it.
    pub value: &'a str,
    /// Whether that value was measured: else it is written muted.
    pub known: bool,
    /// How it stands, if that is said of it.
    pub state: Option<MeasureState>,
    /// The ink of its series in a chart, shown before its name.
    pub series: Option<Pixel>,
    /// Whether it is the line pointed out.
    pub chosen: bool,
    /// Whether the pointer is over it.
    pub hovered: bool,
    /// The ink of a success.
    pub good: Pixel,
}

impl MeasureLine<'_> {
    /// The room kept at the end of the line at `rect` for a button of its caller.
    pub fn tool(look: &Look, rect: Rect) -> Rect {
        let (side, _) = ToolButton::sizes(look, ToolHost::Row);
        Rect::new(rect.right() - side, rect.y, side, rect.h)
    }

    /// Draws it at `rect`: from its end, the room of the button, the mark of its state, its value;
    /// its name in what is left.
    pub fn draw(&self, canvas: &mut Canvas, (text, look): (&Text, &Look), rect: Rect) {
        let ground = match (self.chosen, self.hovered) {
            (true, _) => Some(look.accent_soft),
            (false, true) => Some(look.elevated),
            (false, false) => None,
        };
        if let Some(ground) = ground {
            paint::rounded(canvas, rect, look.radius_small, Some(ground), None);
        }
        let side = look.glyph_small;
        let mark = Self::tool(look, rect).x - look.gap - side;
        if let Some(state) = self.state {
            let at = (mark, centred_in(rect.y, rect.h, side));
            Glyph::put(
                canvas,
                text,
                state.glyph(),
                (at, side),
                state.ink(look, self.good),
            );
        }
        // A value to look at wears the ink of its state, beside its mark.
        let ink = match self.state {
            Some(state @ (MeasureState::Watch | MeasureState::Bad)) => state.ink(look, self.good),
            _ if self.known => look.text,
            _ => look.muted,
        };
        let end = mark - look.gap;
        let start = Words::write_right(
            canvas,
            text,
            (end, rect.y, rect.h),
            (look.value_style, ink),
            self.value,
        );
        let mut x = rect.x + look.gap;
        if let Some(series) = self.series {
            x = swatch(canvas, look, (x, rect.y, rect.h), series);
        }
        let room = (start - look.gap - x).max(0);
        Words::write(
            canvas,
            text,
            (x, rect.y, rect.h),
            (Style::Label, look.muted),
            self.name,
            room,
        );
    }
}

/// Draws the square of a series from `x` in the band `y`, `height` high; where what it names starts.
fn swatch(canvas: &mut Canvas, look: &Look, (x, y, height): (i64, i64, i64), ink: Pixel) -> i64 {
    let side = look.gap.max(1);
    let at = Rect::new(x, y, side, height).square_at_start(side);
    paint::rounded(canvas, at, look.edge, Some(ink), None);
    x + side + look.gap
}

/// What a pill shows.
#[derive(Clone, Copy, Debug)]
pub struct MeasurePill<'a> {
    /// The value read first, in the ink of its state.
    pub value: &'a str,
    /// The value beside it.
    pub time: &'a str,
    /// How the first stands.
    pub state: Option<MeasureState>,
    /// The curve, and how it is drawn.
    pub chart: (&'a LiveChart, ChartSpec<'a>),
    /// The ink of a success.
    pub good: Pixel,
}

/// Where the pieces of a pill lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PillParts {
    /// Its card.
    pub card: Rect,
    /// The button that puts it away.
    pub close: Rect,
    value: Rect,
    time: Rect,
    curve: Rect,
}

impl PillParts {
    /// What it draws, its shadow with it.
    pub fn reach(&self, look: &Look) -> Rect {
        Toolbar::reach(look, self.card)
    }
}

impl MeasurePill<'_> {
    /// The pieces of a pill whose card starts at `at`; the same whatever it reads, unless its
    /// first value outgrows its room.
    pub fn parts(&self, (text, look): (&Text, &Look), at: (i64, i64)) -> PillParts {
        let (pad, gap) = (look.gap, look.gap);
        let height = look.control;
        let piece = |x: i64, wide: i64| Rect::new(x, at.1, wide, height);
        let mark = look.glyph_small + gap;
        let least = text.width(look.value_style, WIDEST_TIME);
        let first = mark + text.width(Style::Strong, self.value).max(least);
        let value = piece(at.0 + pad, first);
        let second = text.width(look.value_style, self.time).max(least);
        let time = piece(value.right() + gap, second);
        let curve = piece(time.right() + gap, height * CURVE_CONTROLS);
        let (side, _) = ToolButton::sizes(look, ToolHost::Tab);
        let close = piece(curve.right() + gap, side);
        PillParts {
            card: Rect::new(at.0, at.1, close.right() + pad - at.0, height),
            close,
            value,
            time,
            curve,
        }
    }

    /// Where a card `size` large asked at `at` lies: within `view`, off every one of `taken` by
    /// the shortest way; as near as `view` lets it when nothing is free.
    pub fn place(size: (i64, i64), at: (i64, i64), view: Rect, taken: &[Rect]) -> (i64, i64) {
        let within = |(x, y): (i64, i64)| {
            (
                x.min(view.right() - size.0).max(view.x),
                y.min(view.bottom() - size.1).max(view.y),
            )
        };
        let free = |at: (i64, i64)| {
            let card = Rect::new(at.0, at.1, size.0, size.1);
            !taken.iter().any(|other| other.overlaps(&card))
        };
        let asked = within(at);
        if free(asked) {
            return asked;
        }
        // Beside, over or under each thing met, or in the corner two of them leave.
        let edges_x = |other: &Rect| [other.x - size.0, other.right(), asked.0];
        let edges_y = |other: &Rect| [other.y - size.1, other.bottom(), asked.1];
        taken
            .iter()
            .flat_map(|one| edges_x(one).into_iter())
            .flat_map(|x| taken.iter().flat_map(edges_y).map(move |y| (x, y)))
            .filter(|at| within(*at) == *at && free(*at))
            .min_by_key(|at| {
                let (across, down) = (at.0 - asked.0, at.1 - asked.1);
                across * across + down * down
            })
            .unwrap_or(asked)
    }

    /// Draws it at `parts` as [`Self::parts`] gave them, `over` the pointer being on its card,
    /// `close` the state of its button.
    pub fn draw(
        &self,
        (canvas, shadow): (&mut Canvas, &mut paint::Shadow),
        (text, look): (&Text, &Look),
        parts: &PillParts,
        (over, close): (bool, &ButtonState),
    ) {
        let (color, blur, drop) = look.furniture_shadow;
        shadow.draw(canvas, parts.card, look.radius_large, (blur, drop), color);
        let ground = if over { look.elevated } else { look.surface };
        let edge = Some((look.border, look.edge));
        paint::rounded(canvas, parts.card, look.radius_large, Some(ground), edge);
        let side = look.glyph_small;
        let ink = self
            .state
            .map_or(look.muted, |state| state.ink(look, self.good));
        let Rect { x, y, w, h } = parts.value;
        if let Some(state) = self.state {
            Glyph::put(
                canvas,
                text,
                state.glyph(),
                ((x, centred_in(y, h, side)), side),
                ink,
            );
        }
        let mark = side + look.gap;
        let strong = (Style::Strong, ink);
        Words::write(canvas, text, (x + mark, y, h), strong, self.value, w - mark);
        let Rect { x, y, w, h } = parts.time;
        let quiet = (look.value_style, look.muted);
        Words::write(canvas, text, (x, y, h), quiet, self.time, w);
        let (chart, spec) = &self.chart;
        let spec = ChartSpec { ground, ..*spec };
        chart.draw(
            canvas,
            look,
            parts.curve.inset_y(look.edge * TWICE + look.edge),
            &spec,
        );
        let (side, _) = ToolButton::sizes(look, ToolHost::Tab);
        let at = parts.close;
        ToolButton::draw_kept(
            canvas,
            (text, look),
            (ToolHost::Tab, Icon::Close),
            (at.x, centred_in(at.y, at.h, side)),
            close,
            (false, false, None),
        );
    }
}

/// The names of the series of a chart on one line, each after its ink, as many as fit.
pub struct ChartLegend;

impl ChartLegend {
    /// Draws `series` (its ink, its words) in `rect`, from its start.
    pub fn draw(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        series: &[(Pixel, &str)],
    ) {
        let mut x = rect.x;
        for &(ink, words) in series {
            if x + look.gap * TWICE >= rect.right() {
                return;
            }
            x = swatch(canvas, look, (x, rect.y, rect.h), ink);
            let style = (Style::Label, look.muted);
            let band = (x, rect.y, rect.h);
            x = Words::write(canvas, text, band, style, words, rect.right() - x);
            x += look.gap * TWICE;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MeasureLine, MeasurePill, MeasureState};
    use crate::canvas::rgb;
    use crate::icons::Icon;
    use crate::widgets::test_kit::{count_of, filled_canvas, look, text_with};
    use crate::widgets::{ButtonState, ChartLay, ChartSpec, GRADUATIONS, LiveChart, Rect};

    const VIEW: Rect = Rect {
        x: 100,
        y: 50,
        w: 800,
        h: 600,
    };
    const SIZE: (i64, i64) = (200, 30);

    /// The pill stays in the view and off what lies there, by the shortest way. Fault to see
    /// failing: a pill dropped out of the view, or left over a bar.
    #[test]
    fn a_pill_stays_in_the_view_and_off_the_bars() {
        let place = |at, taken: &[Rect]| MeasurePill::place(SIZE, at, VIEW, taken);
        assert_eq!(place((300, 200), &[]), (300, 200));
        assert_eq!(place((-500, 9000), &[]), (100, 620));
        let bar = Rect::new(100, 50, 800, 40);
        assert_eq!(place((700, 60), &[bar]), (700, 90), "pushed under the bar");
        let side = Rect::new(860, 50, 40, 600);
        let at = place((900, 0), &[bar, side]);
        assert_eq!(at, (660, 90), "in the corner the two bars leave");
        // A view all taken: within it all the same.
        assert_eq!(place((0, 0), &[VIEW]), (100, 50));
    }

    /// Each state has a glyph of its own, and drawing a line or a pill allocates nothing. Fault to
    /// see failing: two states told by their color alone, or a bad one by the cross of a button.
    #[test]
    fn a_state_is_told_by_its_glyph_and_nothing_is_allocated() {
        let states = [MeasureState::Good, MeasureState::Watch, MeasureState::Bad];
        for (at, state) in states.iter().enumerate() {
            for other in &states[at + 1..] {
                assert_ne!(state.glyph(), other.glyph());
            }
            assert_ne!(state.glyph(), Icon::Close, "read as a button that closes");
        }
        let text = text_with(1.0, &crate::settings::TextValues::default());
        let look = look(1.0);
        let good = rgb(1, 200, 3);
        let mut canvas = filled_canvas(600, 80, rgb(0, 0, 0));
        let mut shadow = super::paint::Shadow::default();
        let mut chart = LiveChart::new(8, 1);
        chart.push(&[Some(3.0)]);
        let line = MeasureLine {
            name: "Images",
            value: "60",
            known: true,
            state: Some(MeasureState::Good),
            series: None,
            chosen: false,
            hovered: false,
            good,
        };
        let inks = [good];
        let spec = ChartSpec {
            lay: ChartLay::Lines,
            inks: &inks,
            limit: None,
            least_worst: false,
            graduations: [None; GRADUATIONS],
            marked: None,
            ground: look.surface,
        };
        let pill = MeasurePill {
            value: "60 img/s",
            time: "16,7 ms",
            state: Some(MeasureState::Good),
            chart: (&chart, spec),
            good,
        };
        let mut draw = || {
            line.draw(&mut canvas, (&text, &look), Rect::new(0, 0, 300, 24));
            let parts = pill.parts((&text, &look), (10, 36));
            let lit = (false, &ButtonState::default());
            pill.draw((&mut canvas, &mut shadow), (&text, &look), &parts, lit);
        };
        // The glyphs are drawn once into their store.
        draw();
        assert_eq!(allocation_counter::measure(draw).count_total, 0);
        assert!(count_of(&canvas, good) > 0, "the marks wear their ink");
    }
}
