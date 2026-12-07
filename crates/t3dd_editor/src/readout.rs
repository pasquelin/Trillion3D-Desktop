//! The readout of the engine, what a developer reads to know where the editor stands. In the
//! header three figures, « 120 FPS │ 7,1 ms │ RAM 375 Mio », parted by the rule of a bar, no
//! glyph before them: the images shown a second (never more than the screen shows), the time of
//! the work of an image (a tenth always written) and the memory; the number of the first two in
//! one colour, that of a warning when the time of an image nears the budget of an image shown and
//! of a refusal past it, the units muted; at rest (the editor draws only when something changed)
//! no rate at all, the memory alone. Only an image that drew the view counts: one of the
//! interface alone shows no rate. The images a second are counted two ways, switched by a click
//! on it and kept from one launch to the next: image by image (one over the time since the image
//! shown before, never an average: the default) or over a window of time (`--readout-period`);
//! the time and the memory are means over that window either way. Its bubble says each figure in
//! a sentence: the way in force, the budget of an image shown, the share of it taken and where it
//! goes. In the status bar: the images shown a second against the rate of the screen, and those
//! late. The words are written again only when a figure as written changes, and nothing is
//! allocated once their room is made.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use crate::handoff::BusyCounts;
use crate::labels::{self, Label, Language};
use crate::shell::ReadoutPlace;
use crate::theme;
use t3dd_controls::canvas::Pixel;
use t3dd_controls::widgets;

/// How the readout counts: each figure that of the last image shown, or smoothed over a window
/// of time. A choice of the person, kept with the layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ReadoutMode {
    /// Each figure is the last image's: the images a second one over the time since the image
    /// shown before it. The default.
    #[default]
    Image,
    /// Each figure is the mean of the images of a window of time (`--readout-period`).
    Period,
}

impl ReadoutMode {
    /// Fixed (format): each mode, and its name in the file of the layout.
    pub(crate) const NAMED: [(Self, &'static str); 2] =
        [(Self::Image, "image"), (Self::Period, "period")];

    /// Its name in the file of the layout.
    pub(crate) fn name(self) -> &'static str {
        Self::NAMED
            .iter()
            .find(|(mode, _)| *mode == self)
            .map_or("", |(_, name)| name)
    }

    /// The mode of `name` in the file of the layout, if one.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::NAMED
            .iter()
            .find(|(_, named)| *named == name)
            .map(|(mode, _)| *mode)
    }

    /// The other mode: what a click on the readout switches to.
    pub(crate) fn other(self) -> Self {
        match self {
            Self::Image => Self::Period,
            Self::Period => Self::Image,
        }
    }
}

/// Fixed (structure): the parts of the work of an image: the view, the interface, the copy of the
/// layer into the image, the presentation.
pub(crate) const PART_COUNT: usize = 4;

/// The time of each part of the work of an image: the view, the interface (the frame, the panels,
/// the bars over the view), the copy of the layer into the image, the presentation.
pub(crate) type Parts = [Duration; PART_COUNT];

/// The words of each part, in the order of [`Parts`].
const PARTS: [Label; PART_COUNT] = [
    Label::PartView,
    Label::PartInterface,
    Label::PartCopy,
    Label::PartPresent,
];

/// Fixed (standard): the bytes of a kibibyte (IEC 80000-13), and each unit of a size so many of
/// the one before.
const KIBI: f64 = 1024.0;

/// Fixed (math): milliseconds in a second (and millihertz in a hertz). The one writing of the
/// thousand, read by the other modules.
pub(crate) const MILLI: f64 = t3dd_base::MS_PER_SECOND as f64;
/// Fixed (math): tenths in one, read by the other modules.
pub(crate) const TENTHS: f64 = 10.0;
/// Fixed (math): hundredths in one.
const PERCENT: f64 = 100.0;

/// Fixed (structure): the figures of the readout: the images a second, the time of an image, the
/// memory.
pub(crate) const FIGURES: usize = 3;

/// Fixed (format): what stands between two figures of a sentence, in the bubble and in the status
/// bar (the header parts its figures with the rule of a bar).
const SEPARATOR: &str = " · ";

/// Fixed (structure): the words of a size: those of `units` of the web editor.
const UNITS: [Label; 4] = [
    Label::UnitByte,
    Label::UnitKibibyte,
    Label::UnitMebibyte,
    Label::UnitGibibyte,
];

/// A size as written: its unit (a place of [`UNITS`]) and its value in tenths of that unit, one
/// decimal below ten, none above (then a whole number of tenths).
fn size_shown(bytes: u64) -> (usize, u64) {
    let mut value = bytes as f64;
    let mut unit = 0;
    // The next unit from a thousand as written (rounded): never four digits in a room of three.
    while unit + 1 < UNITS.len() && value.round() >= MILLI {
        value /= KIBI;
        unit += 1;
    }
    let tenths = if value < TENTHS && unit > 0 {
        (value * TENTHS).round()
    } else {
        value.round() * TENTHS
    };
    (unit, tenths as u64)
}

/// Writes a size as written (see [`size_shown`]) into `out` as the web editor writes one in
/// `language`: in the next unit, up to the gibibyte, once it reads a thousand (rounded) in the one
/// before, one decimal below ten, none above, the unit after a space that does not break. Where
/// its number lies.
fn write_size(out: &mut String, (unit, tenths): (usize, u64), language: Language) -> Number {
    let digits = usize::from(tenths < PERCENT as u64 && unit > 0);
    let start = out.len();
    let _ = widgets::write_number(out, tenths as f64 / TENTHS, digits, labels::decimal_sign());
    let end = out.len();
    let _ = write!(out, "\u{a0}{}", UNITS[unit].text(language));
    (start, end)
}

/// Writes a time of `tenths` of a millisecond, one decimal, then [`MILLIS_UNIT`]. Where its number
/// lies.
fn write_millis(out: &mut String, tenths: u32) -> Number {
    let start = out.len();
    let _ = widgets::write_number(out, f64::from(tenths) / TENTHS, 1, labels::decimal_sign());
    let end = out.len();
    out.push_str(MILLIS_UNIT);
    (start, end)
}

/// Fixed (format): the unit of a time after its number.
const MILLIS_UNIT: &str = "\u{a0}ms";

/// Where a number lies in its words: its first byte and the byte after its last.
pub(crate) type Number = (usize, usize);

/// Words and where their number lies in them.
pub(crate) type Numbered<'w> = (&'w str, Number);

/// The digits of `value`, one at least.
fn digits(value: u64) -> u32 {
    value.checked_ilog10().map_or(1, |log| log + 1)
}

/// Writes into `out` the widest number of `whole` digits before the decimal sign of the system
/// and `decimals` after it (none: no sign), nines: its digits having one width, as wide as any
/// number of that size. Where it lies.
fn write_widest(out: &mut String, (whole, decimals): (u32, usize)) -> Number {
    let start = out.len();
    for _ in 0..whole {
        out.push('9');
    }
    if decimals > 0 {
        out.push(labels::decimal_sign());
        for _ in 0..decimals {
            out.push('9');
        }
    }
    (start, out.len())
}

/// The time of `work` in tenths of a millisecond and its share of the budget of an image shown of
/// `budget_ms` in hundredths, as written.
fn work_shown(work: Duration, budget_ms: f64) -> (u32, u32) {
    let millis = work.as_secs_f64() * MILLI;
    (
        (millis * TENTHS).round() as u32,
        (share_of(work, budget_ms) * PERCENT).round() as u32,
    )
}

/// The share of the budget of an image shown of `budget_ms` that `work` takes, unrounded.
fn share_of(work: Duration, budget_ms: f64) -> f64 {
    work.as_secs_f64() * MILLI / budget_ms.max(f64::MIN_POSITIVE)
}

/// The budget of an image shown, in milliseconds: the screen's period of `period_ms` times the
/// periods an image is held on it, as the `gapped` times between two images of the view shown one
/// after the other, `seconds` in all, say (one at least: the screen's rate, or fewer images, each
/// shown for so many periods; none such, an image of the view alone after a pause: the screen's
/// period). The rule the web editor's readout follows too.
fn budget_ms(period_ms: f32, (gapped, seconds): (u32, f64)) -> f64 {
    let period = f64::from(period_ms).max(f64::MIN_POSITIVE);
    let held = f64::from(gapped) / seconds.max(f64::MIN_POSITIVE);
    let periods = if held > 0.0 {
        (MILLI / period / held).round().max(1.0)
    } else {
        1.0
    };
    period * periods
}

/// How the work of an image stands against its budget: the colour of the images a second and of
/// the time of an image.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Budget {
    /// Under `theme::chart().readout_near_budget` of it: the colour of text.
    #[default]
    Within,
    /// From it to `theme::chart().readout_over_budget` of it: the colour of a warning.
    Near,
    /// Past it: the screen waits for the image, the colour of a refusal.
    Over,
}

impl Budget {
    /// Where `work` stands against a budget of `budget_ms`, compared unrounded.
    fn of(work: Duration, budget_ms: f64) -> Self {
        let share = share_of(work, budget_ms);
        let chart = theme::chart();
        if share > chart.readout_over_budget {
            Self::Over
        } else if share >= chart.readout_near_budget {
            Self::Near
        } else {
            Self::Within
        }
    }
}

/// The images a second of `images` over `seconds`, never more than the screen of `period_ms`
/// shows: an image made sooner waits for the screen all the same.
fn rate_shown(images: f64, seconds: f64, period_ms: f32) -> Option<u32> {
    let screen = MILLI / f64::from(period_ms).max(f64::MIN_POSITIVE);
    (seconds > 0.0).then(|| (images / seconds).min(screen).round() as u32)
}

/// The figures shown, at the precision they are written: two that are equal write the same words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Figures {
    /// The way of counting, and its window in milliseconds.
    mode: (ReadoutMode, u32),
    /// The images shown a second; none at rest, or for an image after a pause.
    rate: Option<u32>,
    /// The time of the work of an image in tenths of a millisecond, and its share of the budget of
    /// an image shown in hundredths, means over the window; none at rest (an image of the
    /// interface alone tells nothing of the view). Where that work stands against the budget, the
    /// budget in tenths of a millisecond, and the images a second it allows, worked out from the
    /// budget unrounded.
    work: Option<(u32, u32)>,
    standing: Budget,
    budget: (u32, u32),
    /// The time of each part of that work, in tenths of a millisecond.
    parts: [u32; PART_COUNT],
    /// The period of the screen in tenths of a millisecond, and its rate a second.
    screen: (u32, u32),
    /// The images presented a second over the window, and those late in it; none at rest.
    shown: Option<(u32, u32)>,
    /// The memory the program holds, as written (see [`size_shown`]), when the system says it.
    memory: Option<(usize, u64)>,
    /// What the busy queue cost the windows that present, since the opening.
    busy: BusyCounts,
}

impl Figures {
    /// What its bubble says: the way of counting, the screen, the time of an image, its share and
    /// its parts (not the rate, which changes image by image).
    fn explained(&self) -> Self {
        Self {
            rate: None,
            shown: None,
            memory: None,
            ..*self
        }
    }
}

/// The words the readout writes: in the header its three figures, the images a second, the time
/// of an image and the memory (« 120 FPS », « 7,1 ms », « RAM 375 Mio »; the memory alone at
/// rest), each with its usual reading, the room it takes at least; in its bubble, a sentence a
/// figure; in the status bar.
#[derive(Debug, Default)]
pub(crate) struct Words {
    pub(crate) rate: String,
    pub(crate) work: String,
    pub(crate) memory: String,
    /// Where the number of each of `rate`, `work` and `memory` lies in it: written in the colour
    /// of its figure, the words around it muted.
    pub(crate) numbers: [Number; FIGURES],
    /// The usual reading of each figure, in the same order: its widest number of its usual size
    /// (as many digits as the rate of the screen, three at least; 99,9 ms; 999 Mio) with its
    /// words. A figure takes the room of the wider of its usual reading and of itself, set at its
    /// end: its unit never moves while it reads no wider, as in the web editor's readout.
    pub(crate) usual: [String; FIGURES],
    /// Where the number of each usual reading lies in it: measured in the same parts as its
    /// figure, so that a figure as wide as its usual reading takes no more room.
    pub(crate) usual_numbers: [Number; FIGURES],
    pub(crate) bubble: String,
    pub(crate) status: String,
}

impl Words {
    /// Its room made once for words of `bytes` each.
    pub(crate) fn with_room(bytes: usize) -> Self {
        Self {
            rate: String::with_capacity(bytes),
            work: String::with_capacity(bytes),
            memory: String::with_capacity(bytes),
            numbers: [(0, 0); FIGURES],
            usual: std::array::from_fn(|_| String::with_capacity(bytes)),
            usual_numbers: [(0, 0); FIGURES],
            bubble: String::with_capacity(bytes),
            status: String::with_capacity(bytes),
        }
    }

    /// The three figures of the header in their order, each with where its number lies, and its
    /// usual reading with where its number lies; an empty one is not shown.
    pub(crate) fn figures(&self) -> [(Numbered<'_>, Numbered<'_>); FIGURES] {
        let lines = [&self.rate, &self.work, &self.memory];
        std::array::from_fn(|index| {
            (
                (lines[index].as_str(), self.numbers[index]),
                (self.usual[index].as_str(), self.usual_numbers[index]),
            )
        })
    }

    /// Writes `figures` in `language`; the usual readings and the bubble only if what they say
    /// changed (`explains`: the screen, the way of counting, the time of an image, the language).
    fn write(&mut self, figures: &Figures, language: Language, explains: bool) {
        let Self {
            rate,
            work,
            memory,
            numbers,
            usual,
            usual_numbers,
            bubble,
            status,
        } = self;
        for words in [&mut *rate, &mut *work, &mut *memory, &mut *status] {
            words.clear();
        }
        *numbers = [(0, 0); FIGURES];
        let per_second = Label::PerSecond.text(language);
        let memory_name = Label::ReadoutMemory.text(language);
        // The usual reading of each figure: as many digits as the rate of the screen (three at
        // least), then the usual sizes of the time and of the memory; written again only with the
        // bubble, since only the screen and the language change them.
        if explains {
            let rate_digits = digits(u64::from(figures.screen.1)).max(theme::READOUT_RATE_DIGITS);
            for words in usual.iter_mut() {
                words.clear();
            }
            usual_numbers[0] = write_widest(&mut usual[0], (rate_digits, 0));
            let _ = write!(usual[0], " {per_second}");
            usual_numbers[1] = write_widest(&mut usual[1], (theme::READOUT_WORK_DIGITS, 1));
            usual[1].push_str(MILLIS_UNIT);
            let _ = write!(usual[2], "{memory_name} ");
            usual_numbers[2] = write_widest(&mut usual[2], (theme::READOUT_MEMORY_DIGITS, 0));
            let _ = write!(usual[2], "\u{a0}{}", Label::UnitMebibyte.text(language));
        }
        // At rest no rate at all, neither a dash nor its unit: the memory alone. The time of an
        // image goes with the rate, a figure of its own, never written longer than its most (a
        // longer one shows in the colour of a refusal).
        if let Some(images) = figures.rate {
            let _ = write!(rate, "{images}");
            numbers[0] = (0, rate.len());
            let _ = write!(rate, " {per_second}");
            if let Some((tenths, _)) = figures.work {
                numbers[1] = write_millis(work, tenths.min(theme::READOUT_MOST_TENTHS));
            }
        }
        if let Some(size) = figures.memory {
            let _ = write!(memory, "{memory_name} ");
            numbers[2] = write_size(memory, size, language);
        }
        if let Some((shown, late)) = figures.shown {
            let _ = write!(
                status,
                "{shown} / {} {per_second}{SEPARATOR}{late} {}",
                figures.screen.1,
                Label::ReadoutLate.text(language)
            );
        }
        // The bubble, a sentence a figure in everyday words: the images a second and what a click
        // does; the time of an image against the budget of an image shown; its share of it and
        // where it goes; the memory.
        if !explains {
            return;
        }
        bubble.clear();
        let mut window = widgets::Small::new();
        let _ = write!(window, "{}", figures.mode.1);
        let said = match figures.mode.0 {
            ReadoutMode::Image => Label::ReadoutRateImage,
            ReadoutMode::Period => Label::ReadoutRatePeriod,
        };
        labels::fill(bubble, said.text(language), &[window.as_str()]);
        // The budget of an image shown, the screen's period before any image measured it, and the
        // images a second it allows.
        let (budget, rate) = if figures.budget.0 > 0 {
            figures.budget
        } else {
            figures.screen
        };
        let (mut allowed, mut allowed_rate) = (widgets::Small::new(), widgets::Small::new());
        let _ = widgets::write_number(
            &mut allowed,
            f64::from(budget) / TENTHS,
            1,
            labels::decimal_sign(),
        );
        let _ = allowed.write_str(MILLIS_UNIT);
        let _ = write!(allowed_rate, "{rate}");
        bubble.push(' ');
        labels::fill(
            bubble,
            Label::ReadoutWorkSays.text(language),
            &[window.as_str(), allowed.as_str(), allowed_rate.as_str()],
        );
        if let Some((_, share)) = figures.work {
            let mut shared = widgets::Small::new();
            let _ = write!(shared, "{share}");
            bubble.push(' ');
            labels::fill(
                bubble,
                Label::ReadoutShareSays.text(language),
                &[shared.as_str()],
            );
            for (index, (label, part)) in PARTS.iter().zip(figures.parts).enumerate() {
                bubble.push_str(if index == 0 { " " } else { SEPARATOR });
                let _ = write!(bubble, "{} ", label.text(language));
                write_millis(bubble, part);
            }
        }
        bubble.push(' ');
        bubble.push_str(Label::ReadoutMemorySays.text(language));
        // The busy queue, once it was: the submissions sent again, the images put off, the most
        // sent again for one image, the images of the screen let go.
        if figures.busy.any() {
            let busy = figures.busy;
            let mut counts: [widgets::Small; 4] = std::array::from_fn(|_| widgets::Small::new());
            for (words, count) in
                counts
                    .iter_mut()
                    .zip([busy.retries, busy.put_off, busy.longest_run, busy.let_go])
            {
                let _ = write!(words, "{count}");
            }
            bubble.push(' ');
            labels::fill(
                bubble,
                Label::ReadoutBusySays.text(language),
                &counts.each_ref().map(widgets::Small::as_str),
            );
        }
    }
}

/// The readout: the last image measured, what the images of a window of time measured, the
/// figures it shows, and where.
#[derive(Debug)]
pub(crate) struct Readout {
    /// The window the figures are smoothed over in [`ReadoutMode::Period`]; a time longer than it
    /// between two images is a pause, not the time of an image; that long after the last image,
    /// the readout says it rests (`--readout-period`).
    pub(crate) period: Duration,
    /// The way of counting the figures shown follow.
    mode: ReadoutMode,
    /// When the window under way began, if an image was made since the last one ended.
    window: Option<Instant>,
    /// The images of the window that drew the view, those of them presented, the sum of their
    /// work by part.
    measured: u32,
    viewed: u32,
    parts: Parts,
    /// The images of the window presented, of any kind, and those late; the times between two
    /// images of the view presented one after the other (a pause left out), summed, and their
    /// count: the cadence the view holds, which the budget of an image shown follows.
    presented: u32,
    late: u32,
    gaps: Duration,
    gapped: u32,
    /// When the last image was presented, the last image counted made, the last one that drew
    /// the view; and when the loop last asked an image after the last presented (the time
    /// between an image and the one before it is not a time of rest before it was asked).
    last_presented: Option<Instant>,
    last_image: Option<Instant>,
    last_view: Option<Instant>,
    asked: Option<Instant>,
    /// When the last image that drew the view was presented.
    view_shown: Option<Instant>,
    /// The last image that drew the view, not yet written: its images a second.
    latest: Option<Option<u32>>,
    /// Whether the readout says it rests: then nothing wakes the loop for it.
    resting: bool,
    /// When the memory was last read.
    memory_read: Option<Instant>,
    /// The figures shown, and the language they were written in (none before the first).
    shown: Figures,
    written_in: Option<Language>,
    /// The words changed since an image last drew them.
    pub(crate) changed: bool,
    /// The next image is asked only to write the figures at rest: it is not measured.
    pub(crate) refresh: bool,
    /// Where its words are written over each image: in the header, in the status bar.
    pub(crate) place: ReadoutPlace,
    pub(crate) status_place: ReadoutPlace,
    /// The button it is drawn as in the header, as last drawn: a click on it switches its way of
    /// counting, its bubble shows over it.
    pub(crate) button: crate::ui::Rect,
    /// The facts of the machine its memory is read with.
    facts: t3dd_alloc::MachineMemoryFacts,
    /// What the busy queue cost the windows that present, as last told.
    busy: BusyCounts,
}

impl Readout {
    /// Nothing measured yet; a pause `period` long.
    pub(crate) fn new(period: Duration) -> Self {
        Self {
            period,
            mode: ReadoutMode::default(),
            window: None,
            measured: 0,
            viewed: 0,
            parts: [Duration::ZERO; PART_COUNT],
            presented: 0,
            late: 0,
            gaps: Duration::ZERO,
            gapped: 0,
            last_presented: None,
            last_image: None,
            last_view: None,
            asked: None,
            view_shown: None,
            latest: None,
            resting: true,
            memory_read: None,
            shown: Figures::default(),
            written_in: None,
            changed: true,
            refresh: false,
            place: ReadoutPlace::default(),
            status_place: ReadoutPlace::default(),
            button: crate::ui::Rect::default(),
            facts: t3dd_alloc::read_machine_memory_facts(
                t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES,
            ),
            busy: BusyCounts::default(),
        }
    }

    /// What the busy queue cost the windows that present (`gpu.queue_busy`), since the opening:
    /// said in the bubble once it changed.
    pub(crate) fn queue_busy(&mut self, counts: BusyCounts) {
        self.busy = counts;
    }

    /// The loop asks an image at `now`: the time of the next image is counted from then if no
    /// image was presented since (a rest before it is not its time).
    pub(crate) fn ask(&mut self, now: Instant) {
        self.asked.get_or_insert(now);
    }

    /// When an image must be asked though nothing else asks one: once, a pause after the last
    /// image, to say the readout rests; never at rest.
    pub(crate) fn wake_at(&self) -> Option<Instant> {
        self.last_image
            .filter(|_| !self.resting)
            .map(|last| last + self.period)
    }

    /// An image ended at `at`, its work timed by `parts`: measured if it drew the view, counted as
    /// shown if it was presented, late if the screen waited for it more than
    /// `theme::chart().readout_late_periods` of its `period_ms` after the image before it (a pause left
    /// out). Its images a second: one over the time since the image presented before it, or
    /// since it was asked after a rest, never more than the screen shows. No allocation.
    pub(crate) fn measure(
        &mut self,
        at: Instant,
        parts: Parts,
        (drew_view, presented): (bool, bool),
        period_ms: f32,
    ) {
        self.image_at(at, drew_view);
        // The ask is spent by the image composed for it, presented or not: one presented later
        // counts from the image presented before, never from an ask long past.
        let asked = self.asked.take();
        if presented {
            self.count_presented(at, asked, drew_view, period_ms);
        }
        if drew_view {
            self.measured += 1;
            for (sum, part) in self.parts.iter_mut().zip(parts) {
                *sum += part;
            }
        }
    }

    /// An image, which drew the view if `drew_view`, ended at `at`.
    fn image_at(&mut self, at: Instant, drew_view: bool) {
        self.window.get_or_insert(at);
        self.last_image = Some(at);
        self.resting = false;
        if drew_view {
            self.last_view = Some(at);
        }
    }

    /// An image presented at `at`, the loop having asked it at `asked` after the last presented:
    /// counted as shown, late if the screen waited for it, and, if it drew the view (`drew_view`),
    /// its images a second the ones shown. An image not presented tells no rate: the one shown
    /// stays.
    fn count_presented(
        &mut self,
        at: Instant,
        asked: Option<Instant>,
        drew_view: bool,
        period_ms: f32,
    ) {
        self.presented += 1;
        let before = self.last_presented.replace(at);
        let from = before.max(asked);
        // From the image before, a pause past is no time of this one; from its own ask, even a
        // slow image shows its rate.
        let rate = from
            .map(|from| at.saturating_duration_since(from))
            .filter(|gap| from == asked || *gap <= self.period)
            .and_then(|gap| rate_shown(1.0, gap.as_secs_f64(), period_ms));
        let late = f64::from(period_ms) * theme::chart().readout_late_periods / MILLI;
        let since = |last: Option<Instant>| {
            last.map(|last| at.saturating_duration_since(last))
                .filter(|gap| *gap <= self.period)
        };
        if let Some(gap) = since(before)
            && gap.as_secs_f64() > late
        {
            self.late += 1;
        }
        if drew_view {
            if let Some(gap) = since(self.view_shown.replace(at)) {
                self.gaps += gap;
                self.gapped += 1;
            }
            self.viewed += 1;
            self.latest = Some(rate);
        }
    }

    /// An image composed but not measured (asked only to write the readout again): the ask it
    /// answered is spent, so that the next image's time is counted from its own ask.
    pub(crate) fn skip(&mut self) {
        self.asked = None;
    }

    /// Before an image composed at `now`, the screen's period `period_ms`: the images a second
    /// counted the way `mode` says (image by image, those of the last image that drew the view;
    /// else those of the window under way once it ended); the time of an image, its share and
    /// the status bar, means of the window once it ended, whatever the mode. A pause after the
    /// last image of the view, the figures of the view leave (a dash); a pause after the last
    /// image, the status bar empties. The memory is read again once a pause (one call into the
    /// kernel). The words are written into `words` in `language` only if a figure as written
    /// changed. Whether the memory was read. No allocation once the room of the words is made.
    pub(crate) fn follow(
        &mut self,
        words: &mut Words,
        now: Instant,
        (period_ms, mode): (f32, ReadoutMode),
        language: Language,
    ) -> bool {
        if mode != self.mode {
            self.mode = mode;
            self.latest = None;
        }
        let mut figures = self.shown;
        figures.mode = (mode, self.period.as_millis() as u32);
        figures.busy = self.busy;
        figures.screen = (
            (f64::from(period_ms) * TENTHS).round() as u32,
            (MILLI / f64::from(period_ms)).round() as u32,
        );
        let since = |at: Option<Instant>| at.map(|at| now.saturating_duration_since(at));
        // Image by image: the images a second of the last image.
        if mode == ReadoutMode::Image
            && let Some(rate) = self.latest.take()
        {
            figures.rate = rate;
        }
        if let Some(elapsed) = since(self.window).filter(|elapsed| *elapsed >= self.period) {
            let seconds = elapsed.as_secs_f64();
            if self.measured > 0 {
                let budget = budget_ms(period_ms, (self.gapped, self.gaps.as_secs_f64()));
                let mean = self.parts.iter().sum::<Duration>() / self.measured;
                figures.work = Some(work_shown(mean, budget));
                figures.standing = Budget::of(mean, budget);
                figures.budget = (
                    (budget * TENTHS).round() as u32,
                    (MILLI / budget).round() as u32,
                );
                figures.parts = self
                    .parts
                    .map(|part| work_shown(part / self.measured, budget).0);
                if mode == ReadoutMode::Period {
                    figures.rate = rate_shown(f64::from(self.viewed), seconds, period_ms);
                }
            }
            figures.shown = (self.presented > 0).then(|| {
                (
                    rate_shown(f64::from(self.presented), seconds, period_ms).unwrap_or(0),
                    self.late,
                )
            });
            self.end_window();
        }
        // A pause after the last image of the view: no figure of the view is the present one, nor
        // its budget (the bubble says the screen's period again).
        if since(self.last_view).is_none_or(|rest| rest >= self.period) {
            figures.rate = None;
            figures.work = None;
            figures.budget = (0, 0);
            self.latest = None;
        }
        // A pause after the last image: the readout rests, nothing wakes for it any more.
        if since(self.last_image).is_none_or(|rest| rest >= self.period) {
            figures.shown = None;
            self.resting = true;
            self.end_window();
        }
        let read = since(self.memory_read).is_none_or(|age| age >= self.period);
        if read {
            self.memory_read = Some(now);
            figures.memory = t3dd_alloc::memory_status(&self.facts)
                .resident_bytes
                .map(size_shown);
        }
        let new_language = self.written_in != Some(language);
        if figures != self.shown || new_language {
            let before = std::mem::replace(&mut self.shown, figures);
            self.written_in = Some(language);
            let explains = new_language || figures.explained() != before.explained();
            words.write(&figures, language, explains);
            self.changed = true;
        }
        read
    }

    /// The window under way ends: the next starts at the next image.
    fn end_window(&mut self) {
        self.window = None;
        (self.measured, self.viewed, self.presented, self.late) = (0, 0, 0, 0);
        (self.gaps, self.gapped) = (Duration::ZERO, 0);
        self.parts = [Duration::ZERO; PART_COUNT];
    }

    /// Where it lies in the header, as last drawn.
    pub(crate) fn rect(&self) -> crate::ui::Rect {
        self.button
    }

    /// The colour of the images a second and of the time of an image of the header, one for both,
    /// by where the work of an image stands against the budget of an image shown ([`Budget`]):
    /// that of the text, of a warning, of a refusal; that of the text at rest.
    pub(crate) fn ink(&self, look: &widgets::Look) -> Pixel {
        match self.shown.work.map(|_| self.shown.standing) {
            Some(Budget::Over) => look.danger,
            Some(Budget::Near) => look.warning,
            Some(Budget::Within) | None => look.text,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN_MS: f32 = 1000.0 / 120.0;

    /// One image every `gap`, `count` of them from `start`, each drawing the view in `work` (its
    /// parts in the order of [`Parts`]), presented: the words written before each, counted the
    /// way `mode` says.
    fn images(
        (readout, words, mode): (&mut Readout, &mut Words, ReadoutMode),
        (start, gap, count): (Instant, Duration, u32),
        work: Parts,
    ) -> Instant {
        let mut at = start;
        for _ in 0..count {
            readout.follow(words, at, (SCREEN_MS, mode), Language::French);
            readout.measure(at, work, (true, true), SCREEN_MS);
            at += gap;
        }
        at
    }

    fn ms(tenths: u64) -> Duration {
        Duration::from_micros(tenths * 100)
    }

    /// The images a second the header writes first, if a figure.
    fn rate(words: &Words) -> Option<u32> {
        words.rate.split(' ').next()?.parse().ok()
    }

    /// The figures of the header, a « | » between two (the header parts them with a rule).
    fn line(words: &Words) -> String {
        format!("{}|{}|{}", words.rate, words.work, words.memory)
    }

    /// The header at rest: the memory alone, no rate at all (neither a dash nor its unit).
    fn at_rest(words: &Words) -> bool {
        let line = line(words);
        words.rate.is_empty()
            && words.work.is_empty()
            && !line.contains("FPS")
            && !line.contains('–')
            && words.memory.starts_with("RAM ")
    }

    #[test]
    fn image_by_image_the_header_writes_the_last_image_and_never_more_than_the_screen() {
        let mut readout = Readout::new(Duration::from_millis(200));
        let mut words = Words::with_room(512);
        let mode = ReadoutMode::Image;
        let work = [ms(12), ms(6), ms(3), ms(3)];
        let start = Instant::now();
        // Images every 8.3 ms, made in 2.4 ms: 120 a second, the screen's, 29 % of its time.
        let at = images(
            (&mut readout, &mut words, mode),
            (start, Duration::from_micros(8_333), 30),
            work,
        );
        // « N FPS », « X ms », « RAM … »: three figures, no « · », no bracket, no share in the
        // header.
        let written = line(&words);
        assert!(written.starts_with("120 FPS|2,4\u{a0}ms|RAM "), "{written}");
        assert!(!written.contains(['(', ')', '·']), "{written}");
        assert!(!written.contains('%'), "{written}");
        assert!(!written.contains("possible"), "{written}");
        // The bubble: a sentence a figure, the budget of an image shown, the share of it there.
        for said in [
            "FPS : images montrées par seconde, calculées à chaque image (un clic pour la \
             moyenne sur 200\u{a0}ms).",
            "ms : temps pour fabriquer une image, en moyenne sur 200\u{a0}ms ; le budget d'une \
             image montrée est de 8,3\u{a0}ms (à 120 images par seconde) : au-delà, l'image \
             arrive en retard.",
            "Soit 29\u{a0}% de ce budget : Vue 3D 1,2\u{a0}ms",
            "RAM : mémoire prise par l'application.",
        ] {
            assert!(words.bubble.contains(said), "{said}\n{}", words.bubble);
        }
        assert!(words.bubble.starts_with("FPS"), "{}", words.bubble);
        // Images made sooner than the screen shows them: never more than its rate.
        let at = images(
            (&mut readout, &mut words, mode),
            (at, Duration::from_millis(4), 10),
            work,
        );
        assert_eq!(rate(&words), Some(120), "{}", words.rate);
        // One image 25 ms after the one before: 40 written at once, not a mean of the moments.
        let at = images(
            (&mut readout, &mut words, mode),
            (at + Duration::from_millis(21), Duration::from_millis(8), 1),
            work,
        );
        readout.follow(&mut words, at, (SCREEN_MS, mode), Language::French);
        assert_eq!(rate(&words), Some(40), "{}", words.rate);
    }

    #[test]
    fn image_by_image_a_slow_image_changes_its_own_rate_and_the_time_only_by_its_mean() {
        let mut readout = Readout::new(Duration::from_millis(200));
        let mut words = Words::with_room(512);
        let mode = ReadoutMode::Image;
        let look = crate::test_kit::look(1.0);
        let fast = [ms(20), ms(0), ms(0), ms(0)];
        let gap = Duration::from_micros(8_333);
        let at = images(
            (&mut readout, &mut words, mode),
            (Instant::now(), gap, 30),
            fast,
        );
        // One image made in 12 ms, shown 14 ms after the one before: its rate, 71; the time and
        // its share stay their mean, and the two figures keep the one colour of that time, the
        // colour of text.
        let slow = at + Duration::from_micros(5_667);
        readout.follow(&mut words, slow, (SCREEN_MS, mode), Language::French);
        readout.measure(
            slow,
            [ms(120), ms(0), ms(0), ms(0)],
            (true, true),
            SCREEN_MS,
        );
        readout.follow(&mut words, slow + gap, (SCREEN_MS, mode), Language::French);
        assert_eq!(rate(&words), Some(71), "{}", words.rate);
        assert_eq!(readout.ink(&look), theme::chart().text);
        assert!(!words.work.contains("12,0"), "{}", words.work);
        // The next image, fast: its own rate.
        readout.measure(slow + gap, fast, (true, true), SCREEN_MS);
        readout.follow(
            &mut words,
            slow + gap * 2,
            (SCREEN_MS, mode),
            Language::French,
        );
        assert_eq!(rate(&words), Some(120), "{}", words.rate);
        assert_eq!(readout.ink(&look), theme::chart().text);
        // Over the window the slow image counts in the mean alone: never 12 ms written.
        let mut at = slow + gap * 2;
        for _ in 0..30 {
            at = images((&mut readout, &mut words, mode), (at, gap, 1), fast);
            assert!(!words.work.contains("12,0"), "{}", words.work);
        }
    }

    #[test]
    fn images_longer_than_the_screen_leaves_tint_the_rate_and_the_time_as_a_refusal() {
        for mode in [ReadoutMode::Image, ReadoutMode::Period] {
            let mut readout = Readout::new(Duration::from_millis(200));
            let mut words = Words::with_room(512);
            let look = crate::test_kit::look(1.0);
            // Images of 11.6 ms, the screen leaving 8.3: late, 86 a second.
            images(
                (&mut readout, &mut words, mode),
                (Instant::now(), Duration::from_micros(11_600), 60),
                [ms(116), ms(0), ms(0), ms(0)],
            );
            assert_eq!(readout.ink(&look), theme::chart().danger, "{mode:?}");
            let written = line(&words);
            assert!(
                written.starts_with("86 FPS|11,6\u{a0}ms|RAM "),
                "{mode:?} {written}"
            );
            assert!(!written.contains('%'), "{mode:?} {written}");
        }
    }

    /// The tint of the rate and of the time is the work against the budget of an image shown, the
    /// screen's period times the periods an image is held on it (the web editor's rule), its
    /// thresholds compared unrounded.
    #[test]
    fn the_tint_compares_the_work_to_the_budget_of_an_image_shown_unrounded() {
        let look = crate::test_kit::look(1.0);
        let tint_of = |gap: u64, work: u64| {
            let mut readout = Readout::new(Duration::from_millis(200));
            let mut words = Words::with_room(512);
            images(
                (&mut readout, &mut words, ReadoutMode::Image),
                (Instant::now(), Duration::from_micros(gap), 60),
                [Duration::from_micros(work), ms(0), ms(0), ms(0)],
            );
            readout.ink(&look)
        };
        // A screen of 120, one image in two shown (60 a second): a budget of 16,7 ms.
        assert_eq!(
            tint_of(16_667, 10_000),
            theme::chart().text,
            "10 ms of 16,7"
        );
        assert_eq!(tint_of(16_667, 14_000), look.warning, "14 ms of 16,7");
        assert_eq!(
            tint_of(16_667, 18_000),
            theme::chart().danger,
            "18 ms of 16,7"
        );
        // Every image shown: 8,36 ms of 8,33 is past the budget, though it rounds to its whole.
        assert_eq!(
            tint_of(8_333, 8_360),
            theme::chart().danger,
            "8,36 ms of 8,33"
        );
    }

    /// The bubble says the budget of an image shown, against which the time is tinted, never the
    /// period of the screen alone: a screen of 120 showing one image in two leaves 16,7 ms.
    #[test]
    fn the_bubble_says_the_budget_of_an_image_shown_not_the_period_of_the_screen() {
        let mut readout = Readout::new(Duration::from_millis(200));
        let mut words = Words::with_room(512);
        images(
            (&mut readout, &mut words, ReadoutMode::Image),
            (Instant::now(), Duration::from_micros(16_667), 60),
            [ms(100), ms(0), ms(0), ms(0)],
        );
        for said in [
            "le budget d'une image montrée est de 16,7\u{a0}ms (à 60 images par seconde)",
            "Soit 60\u{a0}% de ce budget",
        ] {
            assert!(words.bubble.contains(said), "{said}\n{}", words.bubble);
        }
        assert!(!words.bubble.contains("8,3"), "{}", words.bubble);
    }

    /// What a busy queue cost the windows (editeur.md, amendment 5) is said in the bubble once it
    /// was busy, and never before.
    #[test]
    fn the_bubble_says_what_the_busy_queue_cost() {
        let mut readout = Readout::new(Duration::from_millis(200));
        let mut words = Words::with_room(512);
        let (image, english) = ((SCREEN_MS, ReadoutMode::Image), Language::English);
        let now = Instant::now();
        readout.follow(&mut words, now, image, english);
        assert!(!words.bubble.contains("queue"), "{}", words.bubble);
        readout.queue_busy(BusyCounts {
            retries: 7,
            put_off: 2,
            longest_run: 5,
            let_go: 1,
        });
        readout.follow(&mut words, now, image, english);
        let said = "7 submissions sent again, 2 images put off to the next update, at most 5 sent \
                    again for one image, 1 images of the screen let go";
        assert!(words.bubble.contains(said), "{}", words.bubble);
    }

    /// A click at rest, its one image of the view after a hover of the interface: its budget is
    /// the screen's period (no cadence held, two images of any kind are none), its tint compared to
    /// it; at rest after it, the bubble says the screen's period again, never the budget of the
    /// window of that click.
    #[test]
    fn a_click_alone_is_held_to_the_period_of_the_screen_and_its_budget_leaves_at_rest() {
        let mut readout = Readout::new(Duration::from_millis(200));
        let mut words = Words::with_room(512);
        let look = crate::test_kit::look(1.0);
        let (image, french) = ((SCREEN_MS, ReadoutMode::Image), Language::French);
        let hover = [ms(0), ms(10), ms(0), ms(0)];
        let view = [ms(100), ms(0), ms(0), ms(0)];
        let hovered = Instant::now();
        readout.follow(&mut words, hovered, image, french);
        readout.measure(hovered, hover, (false, true), SCREEN_MS);
        // The click 50 ms later, its image of the view made in 10 ms, past 8,3.
        let clicked = hovered + Duration::from_millis(50);
        readout.ask(clicked);
        readout.measure(clicked, view, (true, true), SCREEN_MS);
        readout.follow(&mut words, hovered + readout.period, image, french);
        assert_eq!(
            readout.ink(&look),
            theme::chart().danger,
            "{}",
            words.bubble
        );
        // Two clicks 50 ms apart: a budget of 50 ms while they show; at rest, the screen's period
        // in the bubble.
        let again = clicked + Duration::from_secs(1);
        for at in [again, again + Duration::from_millis(50)] {
            readout.follow(&mut words, at, image, french);
            readout.measure(at, view, (true, true), SCREEN_MS);
        }
        readout.follow(&mut words, again + readout.period, image, french);
        let held = "est de 50,0\u{a0}ms";
        assert!(words.bubble.contains(held), "{}", words.bubble);
        let rest = again + Duration::from_millis(50) + readout.period;
        readout.follow(&mut words, rest, image, french);
        let said = "le budget d'une image montrée est de 8,3\u{a0}ms (à 120 images par seconde)";
        assert!(words.bubble.contains(said), "{}", words.bubble);
    }

    /// After a rest, an image the screen did not take and one presented long after it: no rate
    /// counted from the ask long past (never « 1 FPS »), the ask spent by the image composed for
    /// it.
    #[test]
    fn an_ask_is_spent_by_the_image_composed_for_it_presented_or_not() {
        let mut readout = Readout::new(Duration::from_millis(200));
        let mut words = Words::with_room(512);
        let counted = (SCREEN_MS, ReadoutMode::Image);
        let work = [ms(30), ms(0), ms(0), ms(0)];
        let rested = images(
            (&mut readout, &mut words, ReadoutMode::Image),
            (Instant::now(), Duration::from_micros(8_333), 30),
            work,
        ) + Duration::from_secs(1);
        readout.follow(&mut words, rested, counted, Language::French);
        readout.ask(rested);
        let refused = rested + Duration::from_millis(8);
        readout.measure(refused, work, (true, false), SCREEN_MS);
        // Presented 1,5 s after its ask, composed again.
        let shown = rested + Duration::from_millis(1_500);
        readout.measure(shown, work, (true, true), SCREEN_MS);
        readout.follow(&mut words, shown, counted, Language::French);
        assert_eq!(rate(&words), None, "{}", line(&words));
    }

    /// The language changed with the figures as they were: the bubble and the usual readings are
    /// written again in it; a figure alone changing writes neither again.
    #[test]
    fn the_bubble_and_the_usual_readings_follow_the_language() {
        let mut readout = Readout::new(Duration::from_millis(200));
        let mut words = Words::with_room(512);
        let at = images(
            (&mut readout, &mut words, ReadoutMode::Image),
            (Instant::now(), Duration::from_micros(8_333), 40),
            [ms(30), ms(0), ms(0), ms(0)],
        );
        let french = (words.bubble.clone(), words.usual.clone());
        readout.changed = false;
        let counted = (SCREEN_MS, ReadoutMode::Image);
        readout.follow(&mut words, at, counted, Language::English);
        assert!(readout.changed);
        assert_ne!(words.bubble, french.0, "the bubble in English");
        let bubble = &words.bubble;
        assert!(!bubble.contains("images montrées"), "{bubble}");
        let unit = Label::UnitMebibyte.text(Language::English);
        assert!(words.usual[2].ends_with(unit), "{}", words.usual[2]);
        assert_ne!(words.usual, french.1);
    }

    /// On fast screens the bubble says the images a second the budget allows from the budget
    /// unrounded: 144 on a screen of 144, 240 on one of 240, never 145 nor 238.
    #[test]
    fn the_bubble_says_the_rate_of_the_budget_unrounded_on_fast_screens() {
        for hz in [144_u32, 240] {
            let period_ms = 1000.0 / hz as f32;
            let mut readout = Readout::new(Duration::from_millis(200));
            let mut words = Words::with_room(512);
            let gap = Duration::from_secs_f64(1.0 / f64::from(hz));
            let mut at = Instant::now();
            for _ in 0..2 * hz {
                let counted = (period_ms, ReadoutMode::Image);
                readout.follow(&mut words, at, counted, Language::French);
                readout.measure(at, [ms(10), ms(0), ms(0), ms(0)], (true, true), period_ms);
                at += gap;
            }
            let said = format!("(à {hz} images par seconde)");
            assert!(words.bubble.contains(&said), "{said}\n{}", words.bubble);
        }
    }

    /// An image after a rest counts its time from its own ask, even past a pause; an image asked
    /// only to write the readout again spends the ask it answered.
    #[test]
    fn after_a_rest_an_image_counts_from_its_own_ask_and_a_slow_one_shows() {
        let start = Instant::now();
        let mut readout = Readout::new(Duration::from_millis(200));
        let mut words = Words::with_room(512);
        let rested = images(
            (&mut readout, &mut words, ReadoutMode::Image),
            (start, Duration::from_micros(8_333), 30),
            [ms(30), ms(0), ms(0), ms(0)],
        ) + Duration::from_secs(1);
        let (image, french) = ((SCREEN_MS, ReadoutMode::Image), Language::French);
        let drawn = (true, true);
        readout.follow(&mut words, rested, image, french);
        // The readout woken to say it rests: an image asked, not measured.
        readout.ask(rested);
        readout.skip();
        // The camera turned 150 ms later: asked, presented a period after.
        let turned = rested + Duration::from_millis(150);
        readout.ask(turned);
        let shown = turned + Duration::from_micros(8_333);
        readout.measure(shown, [ms(30), ms(0), ms(0), ms(0)], drawn, SCREEN_MS);
        readout.follow(&mut words, shown, image, french);
        assert_eq!(rate(&words), Some(120), "{}", line(&words));
        // A slow image, 300 ms from its ask: its rate shows rather than nothing.
        let later = shown + Duration::from_secs(1);
        readout.follow(&mut words, later, image, french);
        readout.ask(later);
        let slow = later + Duration::from_millis(300);
        readout.measure(slow, [ms(3_000), ms(0), ms(0), ms(0)], drawn, SCREEN_MS);
        readout.follow(&mut words, slow, image, french);
        assert_eq!(rate(&words), Some(3), "{}", line(&words));
    }

    /// The rate alone changing rewrites the header, never the bubble, which does not say it.
    #[test]
    fn the_bubble_is_not_written_again_when_the_rate_alone_changes() {
        let mut readout = Readout::new(Duration::from_millis(200));
        let mut words = Words::with_room(512);
        let mode = ReadoutMode::Image;
        let at = images(
            (&mut readout, &mut words, mode),
            (Instant::now(), Duration::from_micros(8_333), 40),
            [ms(30), ms(0), ms(0), ms(0)],
        );
        for kept in [&mut words.bubble, &mut words.usual[0]] {
            kept.clear();
            kept.push_str("kept");
        }
        // One image a little later: its rate changes, the means of the window do not.
        let next = at - Duration::from_micros(8_333) + Duration::from_micros(10_000);
        readout.measure(next, [ms(30), ms(0), ms(0), ms(0)], (true, true), SCREEN_MS);
        readout.follow(&mut words, next, (SCREEN_MS, mode), Language::French);
        assert_eq!(rate(&words), Some(100), "{}", line(&words));
        assert_eq!(words.bubble, "kept");
        assert_eq!(words.usual[0], "kept", "nor the usual readings");
    }

    #[test]
    fn a_click_changes_how_the_rate_is_counted_and_nothing_else() {
        let period = Duration::from_millis(200);
        let (mut by_image, mut by_window) = (Readout::new(period), Readout::new(period));
        let (mut image_words, mut window_words) = (Words::with_room(512), Words::with_room(512));
        let mut at = Instant::now();
        let mut differ = false;
        for (index, gap) in [8_u64, 20, 11].iter().cycle().take(120).enumerate() {
            let work = [ms(20 + index as u64 % 7), ms(3), ms(1), ms(1)];
            for (readout, words, mode) in [
                (&mut by_image, &mut image_words, ReadoutMode::Image),
                (&mut by_window, &mut window_words, ReadoutMode::Period),
            ] {
                readout.follow(words, at, (SCREEN_MS, mode), Language::French);
                readout.measure(at, work, (true, true), SCREEN_MS);
            }
            // The time, its share and the memory alike either way (the memory read at the same
            // moments); the rate alone counted otherwise.
            assert_eq!(by_image.shown.work, by_window.shown.work);
            assert_eq!(
                by_image.shown.memory.is_some(),
                by_window.shown.memory.is_some()
            );
            differ |= image_words.rate != window_words.rate;
            at += Duration::from_millis(*gap);
        }
        assert!(differ, "the rate counted two ways");
    }

    #[test]
    fn over_a_window_the_figures_are_its_means_and_the_mode_is_said() {
        let mut readout = Readout::new(Duration::from_millis(200));
        let mut words = Words::with_room(512);
        let mode = ReadoutMode::Period;
        let mut at = Instant::now();
        let mut works = Vec::new();
        // Works of 2 and 3 ms in turn: one figure, their mean, never one then the other.
        for index in 0..240_u64 {
            readout.follow(&mut words, at, (SCREEN_MS, mode), Language::French);
            let work = if index % 2 == 0 { ms(20) } else { ms(30) };
            readout.measure(at, [work, ms(0), ms(0), ms(0)], (true, true), SCREEN_MS);
            // The figures of the view, once a window of them ended (the memory alone before).
            if std::mem::take(&mut readout.changed) && rate(&words).is_some() {
                works.push(words.work.clone());
            }
            at += Duration::from_micros(8_333);
        }
        assert!(!works.is_empty());
        assert!(works.iter().all(|work| work == "2,5\u{a0}ms"), "{works:?}");
        assert!(
            words.bubble.starts_with(
                "FPS : images montrées par seconde, en moyenne sur 200\u{a0}ms (un clic pour les \
                 calculer à chaque image)."
            ),
            "{}",
            words.bubble
        );
        assert_eq!(
            words.status, "120 / 120 FPS · 0 en retard",
            "{}",
            words.status
        );
    }

    #[test]
    fn at_rest_the_header_writes_the_memory_alone_after_one_wake_and_nothing_wakes_any_more() {
        for mode in [ReadoutMode::Image, ReadoutMode::Period] {
            let mut readout = Readout::new(Duration::from_millis(200));
            let mut words = Words::with_room(512);
            let start = Instant::now();
            // At rest from the start: the memory alone, nothing to wake for.
            readout.follow(&mut words, start, (SCREEN_MS, mode), Language::French);
            assert!(at_rest(&words), "{mode:?} {}", line(&words));
            assert_eq!(readout.wake_at(), None);
            let at = images(
                (&mut readout, &mut words, mode),
                (start, Duration::from_micros(8_333), 60),
                [ms(20), ms(0), ms(0), ms(0)],
            );
            assert!(rate(&words).is_some(), "{mode:?} {}", words.rate);
            // One wake, a pause after the last image: the memory alone, the status bar empty, no
            // more wake.
            let due = readout.wake_at().unwrap_or(at);
            assert_eq!(
                due,
                at - Duration::from_micros(8_333) + readout.period,
                "{mode:?}"
            );
            readout.follow(&mut words, due, (SCREEN_MS, mode), Language::French);
            assert!(at_rest(&words), "{mode:?} {}", line(&words));
            assert!(words.work.is_empty(), "{mode:?} {}", words.work);
            assert!(words.status.is_empty(), "{mode:?} {}", words.status);
            assert_eq!(readout.wake_at(), None, "{mode:?}");
        }
    }

    #[test]
    fn hovers_of_the_interface_alone_never_show_a_rate_and_a_rest_before_an_image_is_not_its_time()
    {
        let mut readout = Readout::new(Duration::from_millis(200));
        let mut words = Words::with_room(512);
        let mode = ReadoutMode::Image;
        let start = Instant::now();
        let mut at = start;
        for _ in 0..20 {
            at += Duration::from_millis(10);
            readout.follow(&mut words, at, (SCREEN_MS, mode), Language::French);
            readout.measure(at, [ms(0), ms(5), ms(1), ms(1)], (false, true), SCREEN_MS);
            assert!(at_rest(&words), "{}", line(&words));
        }
        // A rest of 150 ms, then the camera turned: the loop asked the image 3 ms before it was
        // presented; the rest is not its time (no 7 images a second).
        at += Duration::from_millis(150);
        readout.ask(at);
        at += Duration::from_millis(3);
        readout.measure(at, [ms(20), ms(5), ms(1), ms(1)], (true, true), SCREEN_MS);
        readout.follow(&mut words, at, (SCREEN_MS, mode), Language::French);
        assert_eq!(rate(&words), Some(120), "{}", words.rate);
    }

    #[test]
    fn the_words_are_written_only_when_a_figure_changes_and_nothing_is_allocated() {
        for mode in [ReadoutMode::Image, ReadoutMode::Period] {
            let mut readout = Readout::new(Duration::from_millis(200));
            let mut words = Words::with_room(512);
            let gap = Duration::from_micros(8_333);
            let mut at = images(
                (&mut readout, &mut words, mode),
                (Instant::now(), gap, 60),
                [ms(25), ms(0), ms(0), ms(0)],
            );
            // The same image again and again: the figures of the view never written again, and
            // the words written only when they change (the memory of the process, which other
            // tests move, alone may).
            let said = |words: &Words| format!("{}|{}", line(words), words.status);
            let view = (words.rate.clone(), words.work.clone());
            for _ in 0..240 {
                readout.changed = false;
                let before = said(&words);
                at = images(
                    (&mut readout, &mut words, mode),
                    (at, gap, 1),
                    [ms(25), ms(0), ms(0), ms(0)],
                );
                assert_eq!(
                    readout.changed,
                    said(&words) != before,
                    "{mode:?}: {}",
                    said(&words)
                );
                assert_eq!((&words.rate, &words.work), (&view.0, &view.1), "{mode:?}");
            }
            // Figures that change: written in their room, never grown nor moved, no allocation.
            let room = (words.work.as_ptr(), words.work.capacity());
            let counted = allocation_counter::measure(|| {
                for index in 0..240_u64 {
                    let work = if index % 3 == 0 { ms(40) } else { ms(25) };
                    at = images((&mut readout, &mut words, mode), (at, gap, 1), [work; 4]);
                }
            });
            assert_eq!(counted.count_total, 0, "{mode:?}: {counted:?}");
            assert_eq!((words.work.as_ptr(), words.work.capacity()), room);
        }
    }

    #[test]
    fn a_mode_is_kept_by_its_name_and_a_click_switches_to_the_other() {
        for (mode, name) in ReadoutMode::NAMED {
            assert_eq!(ReadoutMode::named(name), Some(mode));
            assert_eq!(mode.name(), name);
            assert_ne!(mode.other(), mode);
            assert_eq!(mode.other().other(), mode);
        }
        assert_eq!(ReadoutMode::default(), ReadoutMode::Image);
        assert_eq!(ReadoutMode::named("smoothed"), None);
    }

    #[test]
    fn a_size_is_written_as_the_web_editor_writes_one() {
        let mut out = String::new();
        write_size(&mut out, size_shown(222 * 1024 * 1024), Language::French);
        assert_eq!(out, "222\u{a0}Mio");
        out.clear();
        write_size(&mut out, size_shown(2_254_857_830), Language::English);
        assert!(out.ends_with("\u{a0}GiB") && out.starts_with('2'), "{out}");
        out.clear();
        write_size(&mut out, size_shown(512), Language::French);
        assert_eq!(out, "512\u{a0}o");
        // The next unit once it reads a thousand, rounded: never four digits.
        for (mebibytes, said) in [(999.4, "999\u{a0}Mio"), (999.6, "1,0\u{a0}Gio")] {
            out.clear();
            let bytes = (mebibytes * 1024.0 * 1024.0) as u64;
            write_size(&mut out, size_shown(bytes), Language::French);
            assert_eq!(out, said);
        }
        // Two sizes that write the same words are the same size as written.
        assert_eq!(size_shown(222 << 20), size_shown((222 << 20) + 4096));
    }
}
