//! What the debugging draws, each piece the component of `t3dd_controls`: its panel, by sections
//! that fold, and its pill over the view.

use t3dd_controls::canvas::{Canvas, Pixel, rgb_word};
use t3dd_controls::icons::Icon;
use t3dd_controls::text::Text;
use t3dd_controls::widgets::{
    ButtonState, ChartLay, ChartLegend, ChartScale, ChartSpec, GRADUATIONS, Look, MeasureLine,
    MeasurePill, PillParts, Rect, Shadow, ToolHost, holds,
};

use super::rows::{ROWS, Row, RowSpec, Section};
use super::settings::DebugSettings;
use super::{Chart, Debug, Focus, SIDES, STEPS_NAMED, Step};
use crate::labels::Label;
use crate::panels::{Folds, Lines, lines_area};
use crate::session::PanelId;
use crate::theme;
use crate::ui::{Hit, Paint, Tool};

/// A piece of the debugging a press plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DebugHit {
    /// The pill: a click opens the panel, a drag moves it.
    Pill,
    /// Its button that puts it away.
    PillClose,
    /// A line, by its rank: a click plays the command that reads its detail, said in the log.
    /// Whether it has a value, which its bubble tells from its absence.
    Line { row: u8, known: bool },
    /// A step of the last image, by its place: a click reads the steps of the last image, said in
    /// the log.
    Step(u8),
    /// The button that writes the last image shown in a file.
    Capture,
    /// The button of a line that opens its setting.
    Setting(u8),
    /// The sentence that says what limits the image: a click shows where.
    Sentence,
    /// The button that keeps the lines to watch alone.
    OnlyProblems,
    /// A chart: the pointer over it says the sample under it.
    Chart(Chart),
}

impl DebugHit {
    /// What its bubble says: its name, no action with a shortcut, and what it is or why it has no
    /// value.
    pub(crate) fn tip(self) -> Option<(Label, Option<crate::command::Action>, Option<Label>)> {
        let (name, says) = match self {
            Self::Pill => (Label::DebugPill, Label::DebugPillHelp),
            Self::PillClose => (Label::DebugPillClose, Label::DebugPillCloseHelp),
            Self::Sentence => (Label::DebugSentence, Label::DebugSentenceHelp),
            Self::OnlyProblems => (Label::DebugOnlyProblems, Label::DebugOnlyProblemsHelp),
            Self::Setting(row) => (Row::of_rank(row)?.name, Label::DebugOpenSetting),
            Self::Line { row, known } => {
                let spec = Row::of_rank(row)?;
                let says = match (known, spec.published) {
                    (true, _) => spec.says,
                    (false, true) => Label::DebugNoMeasure,
                    (false, false) => Label::DebugNotPublished,
                };
                (spec.name, says)
            }
            Self::Capture => (Label::DebugCapture, Label::DebugCaptureHelp),
            // The words under a chart say the sample; those of a step are read of the engine.
            Self::Chart(_) | Self::Step(_) => return None,
        };
        Some((name, None, Some(says)))
    }

    /// Whether it lies in the panel, not over the view.
    pub(crate) const fn in_panel(self) -> bool {
        !matches!(self, Self::Pill | Self::PillClose)
    }
}

/// Fixed (structure): the heights of a control a chart is high.
const CHART_CONTROLS: i64 = 3;

/// The inks of the charts, each with one meaning.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Inks {
    /// The whole image.
    image: Pixel,
    /// The processor then the graphics card.
    pub(crate) work: [Pixel; SIDES],
    /// The steps, then the others together.
    pub(crate) steps: [Pixel; STEPS_NAMED + 1],
}

impl Inks {
    /// Those of `settings`, the image in the ink of text and the other steps in the muted one.
    pub(crate) fn of(settings: &DebugSettings, look: &Look) -> Self {
        Self {
            image: look.text,
            work: [settings.processor_ink, settings.card_ink].map(rgb_word),
            steps: [
                rgb_word(settings.step_first_ink),
                rgb_word(settings.step_second_ink),
                rgb_word(settings.step_third_ink),
                rgb_word(settings.step_fourth_ink),
                look.muted,
            ],
        }
    }
}

/// Whether the line `spec` shows: held by the words searched, in its plain name, its technical one
/// or the title of its section, and to watch when only those are asked.
fn shows(paint: &Paint<'_>, debug: &Debug, spec: &RowSpec, filter: &str) -> bool {
    (!debug.only_problems || debug.in_trouble(spec.row))
        && [
            paint.word(spec.name),
            spec.key,
            paint.word(spec.section.title()),
        ]
        .into_iter()
        .any(|words| holds(words, filter))
}

/// Whether the step `step` shows under the lines of its section: held by the words searched, in its
/// plain name, the names of its passes or the title of its section. None is to watch.
fn step_shows(paint: &Paint<'_>, debug: &Debug, step: &Step, filter: &str) -> bool {
    !debug.only_problems
        && [
            step.name.as_str(),
            step.passes.as_str(),
            paint.word(Section::Steps.title()),
        ]
        .into_iter()
        .any(|words| holds(words, filter))
}

/// Paints the panel of the debugging of `session` at `rect`, timed for the line of its own cost.
pub(crate) fn paint(
    paint: &mut Paint<'_>,
    rect: Rect,
    session: &mut crate::session::Session,
    folds: &Folds,
) {
    let began = std::time::Instant::now();
    let filter = crate::ui::search_of(PanelId::Debug)
        .and_then(|place| session.editor.kept().filters.get(usize::from(place)))
        .map_or("", String::as_str);
    let settings = session.settings.followed().debug.now();
    panel(paint, rect, (&mut session.debug, settings), (folds, filter));
    session.debug.drawing = began.elapsed();
}

/// Paints the panel of the debugging at `rect`: its search, what limits the image, its sections with
/// their chart and their lines. Words searched, or the lines to watch alone, open every section that
/// holds one.
fn panel(
    paint: &mut Paint<'_>,
    rect: Rect,
    (debug, settings): (&mut Debug, &DebugSettings),
    (folds, filter): (&Folds, &str),
) {
    let panel = PanelId::Debug;
    let look = paint.inputs.look;
    let inks = Inks::of(settings, &look);
    let shown = folds.shown(panel, crate::panels::sections_of(panel, false));
    let (body, _) = paint.panel(rect, (panel, Label::PanelDebug), Some(shown), None);
    let body = head(paint, body, debug);
    let area = lines_area(paint, body);
    let mut lines = Lines::new(paint, (panel, area), debug.scroll.offset, "");
    // What limits the image first: a press shows where.
    let top = lines.y;
    lines.sentence(paint, debug.sentence());
    if top >= area.y {
        let said = lines.row_at(top, lines.y - top);
        paint.note(said, Hit::Debug(DebugHit::Sentence));
    }
    let sorted = !filter.is_empty() || debug.only_problems;
    let mut any = false;
    for section in Section::ALL {
        let rank = section as u8;
        let held = |spec: &&RowSpec| spec.section == section && shows(paint, debug, spec, filter);
        let step_held = section == Section::Steps
            && debug
                .steps_shown()
                .any(|(_, step, _)| step_shows(paint, debug, step, filter));
        if sorted && !step_held && !ROWS.iter().any(|spec| held(&spec)) {
            continue;
        }
        any = true;
        let open = sorted || folds.open(panel, rank);
        // A section folded still says its first figure.
        let first = ROWS.iter().find(|spec| spec.section == section);
        let aside = first
            .filter(|spec| !open && debug.known(spec.row))
            .map_or("", |spec| debug.text(spec.row));
        if !lines.head(paint, (rank, section.title(), aside), open, None) {
            break;
        }
        if !open {
            continue;
        }
        if !sorted && let Some(chart) = Debug::chart_of(section) {
            draw_chart(paint, &mut lines, (debug, chart), &inks);
        }
        for spec in ROWS.iter().filter(|spec| spec.section == section) {
            if shows(paint, debug, spec, filter) {
                line(paint, &mut lines, (debug, spec), &inks);
            }
        }
        if step_held {
            steps(paint, &mut lines, (debug, filter), &inks);
        }
        // The steps without a time, said where a person looks for it.
        if !sorted
            && section == Section::Steps
            && let Some(why) = debug.untimed()
        {
            lines.sentence(paint, why);
        }
    }
    lines.note(
        paint,
        if any {
            Label::DebugClickHint
        } else {
            Label::DebugNothingToWatch
        },
    );
    lines.finish(&mut paint.inputs.scroll_ends);
}

/// The search of the panel with, at its end, the button that keeps the lines to watch alone and the
/// one that writes the image in a file. The body under them.
fn head(paint: &mut Paint<'_>, body: Rect, debug: &Debug) -> Rect {
    let (rest, [button, capture]) = crate::panels::search_band(paint, PanelId::Debug, body);
    let state = Tool {
        active: debug.only_problems,
        accented: debug.only_problems,
        ..Tool::default()
    };
    let hit = Hit::Debug(DebugHit::OnlyProblems);
    paint.tool(button, hit, Icon::Filter, ToolHost::Header, state);
    let hit = Hit::Debug(DebugHit::Capture);
    paint.tool(
        capture,
        hit,
        Icon::Picture,
        ToolHost::Header,
        Tool::default(),
    );
    rest
}

/// The line of `spec`: its value, how it stands, its series in the charts, and the button of its
/// setting when it hangs on one.
fn line(
    paint: &mut Paint<'_>,
    lines: &mut Lines<'_>,
    (debug, spec): (&Debug, &'static RowSpec),
    inks: &Inks,
) {
    let Some(rect) = lines.block(lines.control) else {
        return;
    };
    let rank = spec.row as u8;
    let known = debug.known(spec.row);
    let hit = Hit::Debug(DebugHit::Line { row: rank, known });
    paint.note(rect, hit);
    let setting = Hit::Debug(DebugHit::Setting(rank));
    let hovered = paint
        .ui
        .hovered
        .is_some_and(|over| over == hit || over == setting);
    let series = match spec.row {
        Row::Processor | Row::ProcessMemory => Some(inks.work[0]),
        Row::Card | Row::CardMemory => Some(inks.work[1]),
        _ => None,
    };
    let drawn = MeasureLine {
        name: paint.word(spec.name),
        value: debug.text(spec.row),
        known,
        state: debug.state(spec.row),
        series,
        chosen: debug.focus == Some(Focus::Line(rank)),
        hovered,
        good: theme::chart().success,
    };
    let look = paint.inputs.look;
    drawn.draw(paint.canvas, (paint.text, &look), rect);
    if spec.setting.is_some() {
        let at = MeasureLine::tool(&look, rect);
        paint.tool(at, setting, Icon::Settings, ToolHost::Row, Tool::default());
    }
}

/// The steps of the last image that `filter` keeps, each with its ink and its time.
fn steps(
    paint: &mut Paint<'_>,
    lines: &mut Lines<'_>,
    (debug, filter): (&Debug, &str),
    inks: &Inks,
) {
    let look = paint.inputs.look;
    let mut time = std::mem::take(&mut paint.inputs.debug_time);
    for (place, step, millis) in debug.steps_shown() {
        if !step_shows(paint, debug, step, filter) {
            continue;
        }
        let Some(rect) = lines.block(lines.control) else {
            continue;
        };
        let hit = Hit::Debug(DebugHit::Step(place));
        paint.note(rect, hit);
        time.clear();
        super::write_time(&mut time, millis, paint.language);
        let drawn = MeasureLine {
            name: &step.name,
            value: &time,
            known: millis.is_some(),
            state: None,
            series: inks.steps.get(usize::from(place)).copied(),
            chosen: false,
            hovered: paint.ui.hovered == Some(hit),
            good: look.text,
        };
        drawn.draw(paint.canvas, (paint.text, &look), rect);
    }
    paint.inputs.debug_time = time;
}

/// The chart `chart` across the panel, the names of its series over it, its scale beside it, the words
/// of the sample pointed under it.
fn draw_chart(
    paint: &mut Paint<'_>,
    lines: &mut Lines<'_>,
    (debug, chart): (&mut Debug, Chart),
    inks: &Inks,
) {
    let look = paint.inputs.look;
    let names = match chart {
        Chart::Images | Chart::Steps => None,
        Chart::Work => Some([Label::DebugProcessor, Label::DebugCard]),
        Chart::Memory => Some([Label::DebugRam, Label::DebugCardMemory]),
    };
    if let Some(names) = names
        && let Some(rect) = lines.block(lines.control)
    {
        let series: [_; SIDES] =
            std::array::from_fn(|side| (inks.work[side], names[side].text(paint.language)));
        ChartLegend::draw(paint.canvas, (paint.text, &look), rect, &series);
    }
    if let Some((rect, seen)) = lines.part(look.control * CHART_CONTROLS) {
        let image = [inks.image];
        let mut spec = ChartSpec {
            lay: match chart {
                Chart::Steps => ChartLay::Stacked,
                Chart::Images | Chart::Work | Chart::Memory => ChartLay::Lines,
            },
            inks: match chart {
                Chart::Images => &image,
                Chart::Work | Chart::Memory => &inks.work,
                Chart::Steps => &inks.steps,
            },
            limit: debug.limit(chart).map(|limit| (limit, look.warning)),
            least_worst: debug.is_rate(chart),
            ways: look.chart_ways,
            graduations: [None; GRADUATIONS],
            marked: debug
                .pointed
                .filter(|(on, _)| *on == chart)
                .map(|(_, sample)| sample),
            ground: look.surface,
        };
        spec.graduations = debug.graduate(chart, &spec);
        let setup = (paint.text, &look);
        let (band, plot) = ChartScale::parts(setup, rect, debug.scale());
        // The curve alone is pointed, never the words of its scale.
        let pointed = Rect {
            x: plot.x,
            w: plot.w,
            ..seen
        };
        paint.note(pointed, Hit::Debug(DebugHit::Chart(chart)));
        let whole = paint.canvas.clip_to((seen.x, seen.y, seen.w, seen.h));
        let shown = (debug.chart(chart), &spec);
        ChartScale::draw(paint.canvas, setup, band, shown, debug.scale());
        debug.chart(chart).draw(paint.canvas, &look, plot, &spec);
        paint.canvas.restore(whole);
    }
    let captions = debug.captions(chart);
    for caption in captions.iter().filter(|caption| !caption.is_empty()) {
        // Wrapped: the steps of an image are more than a line.
        lines.sentence(paint, caption);
    }
}

/// A drop of the pill the host has not written in its settings yet, its shares of the view.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Dropped {
    /// What the settings held at the drop.
    pub(crate) from: (f64, f64),
    /// What they will hold.
    pub(crate) to: (f64, f64),
}

impl Dropped {
    /// Whether the settings, which hold `kept`, wait for one of its two shares still; not once
    /// another place was written.
    pub(crate) fn awaits(&self, kept: (f64, f64)) -> bool {
        let (from, to) = (self.from, self.to);
        kept != to && [from.0, to.0].contains(&kept.0) && [from.1, to.1].contains(&kept.1)
    }
}

/// The pill over the view: where it was last drawn, the shadow it keeps, and its button.
#[derive(Debug, Default)]
pub(crate) struct Pill {
    /// Its pieces, as last laid; none while it does not show.
    pub(crate) parts: Option<PillParts>,
    shadow: Shadow,
    /// Where the pointer carries it, the corner of its card, while it is dragged.
    pub(crate) carried: Option<(i64, i64)>,
    /// Where it was dropped, until its settings hold it.
    pub(crate) dropped: Option<Dropped>,
}

impl Pill {
    /// What it shows of `debug`.
    fn shown<'a>(debug: &'a Debug, look: &Look, inks: &'a Inks) -> MeasurePill<'a> {
        MeasurePill {
            value: debug.text(Row::Rate),
            time: debug.text(Row::ImageTime),
            state: debug.state(Row::Rate),
            chart: (
                debug.chart(Chart::Images),
                ChartSpec {
                    lay: ChartLay::Lines,
                    inks: std::slice::from_ref(&inks.image),
                    limit: debug
                        .limit(Chart::Images)
                        .map(|limit| (limit, look.warning)),
                    least_worst: debug.is_rate(Chart::Images),
                    // Its values are read beside it: too low for a scale in words.
                    ways: look.chart_ways,
                    graduations: [None; GRADUATIONS],
                    marked: None,
                    ground: look.surface,
                },
            ),
            good: theme::chart().success,
        }
    }

    /// Lays it over `view`, `inset` from its edges, off what is `taken` there: where the settings
    /// keep it, or under the pointer that carries it.
    pub(crate) fn lay(
        &mut self,
        (debug, settings): (&Debug, &DebugSettings),
        (text, look): (&Text, &Look),
        (view, inset): (Rect, i64),
        taken: &[Rect],
    ) {
        let inks = Inks::of(settings, look);
        let pill = Self::shown(debug, look, &inks);
        let view = view.inset(inset);
        let size = {
            let card = pill.parts((text, look), (0, 0)).card;
            (card.w, card.h)
        };
        let kept = (settings.pill_x, settings.pill_y);
        self.dropped = self.dropped.filter(|dropped| dropped.awaits(kept));
        let (pill_x, pill_y) = self.dropped.map_or(kept, |dropped| dropped.to);
        let at = self.carried.unwrap_or_else(|| {
            let along = |start: i64, room: i64, share: f64| {
                // A share of the room of the view, in pixels.
                start + (room.max(0) as f64 * share).round() as i64
            };
            (
                along(view.x, view.w - size.0, pill_x),
                along(view.y, view.h - size.1, pill_y),
            )
        });
        let at = MeasurePill::place(size, at, view, taken);
        self.parts = (size.0 <= view.w && size.1 <= view.h).then(|| pill.parts((text, look), at));
    }

    /// The shares of `view`, `inset` from its edges, it lies at: what its settings keep.
    pub(crate) fn shares(&self, view: Rect, inset: i64) -> Option<(f64, f64)> {
        let card = self.parts?.card;
        let view = view.inset(inset);
        let share = |at: i64, room: i64| (at as f64 / room.max(1) as f64).clamp(0.0, 1.0);
        Some((
            share(card.x - view.x, view.w - card.w),
            share(card.y - view.y, view.h - card.h),
        ))
    }

    /// Draws it where it was laid, `hovered` the piece under the pointer.
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        (debug, settings): (&Debug, &DebugSettings),
        (text, look): (&Text, &Look),
        hovered: Option<Hit>,
    ) {
        let Some(parts) = self.parts else {
            return;
        };
        let inks = Inks::of(settings, look);
        let over = |hit| hovered == Some(Hit::Debug(hit));
        let close = ButtonState::hovering(over(DebugHit::PillClose));
        Self::shown(debug, look, &inks).draw(
            (canvas, &mut self.shadow),
            (text, look),
            &parts,
            (over(DebugHit::Pill), &close),
        );
    }
}
