//! The debugging of the engine in the editor
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/360-editeur-vue-du-rendu/001-editeur-vue-du-rendu.md):
//! what the engine measures of itself, read by its own observing commands, shown at a glance by a
//! pill over the view and whole by a panel. Here, what was read: the value of each line of
//! [`rows::ROWS`], how it stands, the samples of the charts, and what limits the image now.
//!
//! A value not read stays absent: written « -- », never a zero. The reading
//! ([`reader::Reader`]) and the drawing ([`view`]) are beside; the module `debug_panel` of the
//! engine measures the window for both this panel and the one it draws itself in a window without
//! an editor.

use std::collections::VecDeque;
use std::fmt::Write as _;

use serde_json::Value;
use t3dd_controls::widgets::{self, ChartSpec, GRADUATIONS, LiveChart, MeasureState};

use crate::labels::{self, Label, Language};
use crate::readout::{Budget, KIBI, MILLI, size_shown, write_size};
use crate::theme;

pub(crate) mod reader;
pub(crate) mod rows;
pub(crate) mod settings;
pub(crate) mod steps;
pub(crate) mod view;

use rows::{ROW_COUNT, ROWS, Row, Section, Unit};
use settings::ImageUnit;

/// Fixed (format): what a line without a value reads.
pub(crate) const NO_VALUE: &str = "--";

/// Fixed (structure): the two that work on an image and hold memory: the processor, the graphics
/// card.
pub(crate) const SIDES: usize = 2;

/// Fixed (structure): the steps of an image with an ink of their own; the others share one.
pub(crate) const STEPS_NAMED: usize = 4;

/// Fixed (structure): the readings that must find the measures shown once asked: the close of the
/// panel, played after the first, may hide them again.
const SEEN_SHOWN: u8 = 2;

/// Fixed (format): the values of the sentence that says why a line stands so: its own, and what bounds it.
const REASONS: usize = 2;

/// Fixed (structure): the lines that say how fast the images follow one another: at rest, none stands
/// well or badly.
const TIMES: [Row; 5] = [
    Row::Rate,
    Row::ImageTime,
    Row::WorstTime,
    Row::Processor,
    Row::Card,
];

/// Fixed (structure): the lines of words under a chart.
pub(crate) const CAPTIONS: usize = 2;

/// The charts of the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Chart {
    /// The images a second each image makes, or its time, and what the screen gives.
    Images,
    /// The processor and the graphics card, each image.
    Work,
    /// The steps of each image read, stacked.
    Steps,
    /// The memory of the editor and that of the graphics card, each reading.
    Memory,
}

/// The size the debugging is shown at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    Closed,
    Pill,
    Open,
}

impl Shown {
    /// Fixed (structure): every size and its name for a command.
    pub(crate) const NAMED: [(Self, &'static str); 3] = [
        (Self::Closed, "closed"),
        (Self::Pill, "pill"),
        (Self::Open, "open"),
    ];

    /// Its name for a command.
    pub(crate) fn key(self) -> &'static str {
        Self::NAMED
            .iter()
            .find(|(shown, _)| *shown == self)
            .map_or("", |(_, key)| key)
    }

    /// The size the switch of the measures `on` and the panel `open` make.
    pub(crate) const fn of(on: bool, open: bool) -> Self {
        match (on, open) {
            (_, true) => Self::Open,
            (true, false) => Self::Pill,
            (false, false) => Self::Closed,
        }
    }
}

/// What limits the image, as far as the measures say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Cause {
    /// Not enough measures to say.
    #[default]
    Unknown,
    /// The engine stopped, or the editor runs without it: nothing is measured.
    Stopped,
    /// The view is still: the measures are those of its last images.
    Still,
    /// The window is hidden: the editor draws nothing, and nothing is read.
    Hidden,
    /// Nothing: the image keeps the rate of the screen.
    Nothing,
    /// The graphics card takes more than the time of an image.
    Card,
    /// The processor does, its waits counted with its work.
    Processor,
    /// Both do: either may be waiting for the other.
    Both,
    /// Both end in time, and images are missing all the same: they wait to be shown.
    Display,
    /// The memory of the graphics card is nearly all taken.
    Memory,
}

/// What [`Cause::of`] reads.
#[derive(Clone, Copy, Debug, Default)]
struct Measures {
    /// Whether the view moves, its measures those of its images now.
    moving: bool,
    at_screen_rate: bool,
    /// The times of the processor and of the card, of the same reading, and the time the screen
    /// gives an image, in milliseconds.
    processor: Option<f64>,
    card: Option<f64>,
    budget: Option<f64>,
    memory_short: bool,
}

impl Cause {
    /// What limits the image as `read` says it, `over` the share of the time of an image past
    /// which its work is late: never guessed, « unknown » when a measure it needs is missing.
    fn of(read: Measures, over: f64) -> Self {
        if read.memory_short {
            return Self::Memory;
        }
        let (Some(processor), Some(card), Some(budget)) = (read.processor, read.card, read.budget)
        else {
            return if read.at_screen_rate && read.moving {
                Self::Nothing
            } else {
                Self::Unknown
            };
        };
        if !read.moving {
            Self::Still
        } else if read.at_screen_rate {
            Self::Nothing
        } else {
            // The time of the processor counts its waits: with a card late too, it accuses nobody.
            match (processor > budget * over, card > budget * over) {
                (false, false) => Self::Display,
                (false, true) => Self::Card,
                (true, false) => Self::Processor,
                (true, true) => Self::Both,
            }
        }
    }

    /// Its name for a command.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Stopped => "stopped",
            Self::Still => "still",
            Self::Hidden => "hidden",
            Self::Nothing => "nothing",
            Self::Card => "gpu",
            Self::Processor => "cpu",
            Self::Both => "both",
            Self::Display => "display",
            Self::Memory => "memory",
        }
    }

    /// The section that shows it.
    pub(crate) const fn section(self) -> Section {
        match self {
            Self::Card => Section::Steps,
            Self::Processor | Self::Both => Section::Work,
            Self::Memory => Section::Memory,
            Self::Unknown
            | Self::Stopped
            | Self::Still
            | Self::Hidden
            | Self::Nothing
            | Self::Display => Section::Image,
        }
    }
}

/// The line or the section a command pointed out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Focus {
    Section(Section),
    Line(u8),
}

/// A step of an image: the pass that stands for it ([`steps::key_of`]), its name in the language of
/// the window, and the names of the passes it is made of.
#[derive(Debug, Default)]
pub(crate) struct Step {
    key: String,
    pub(crate) name: String,
    pub(crate) passes: String,
}

/// What the debugging read of the engine, and how its panel shows it.
#[derive(Debug)]
pub(crate) struct Debug {
    /// The number of each line, and the words of those that have words.
    numbers: [Option<f64>; ROW_COUNT],
    words: [String; ROW_COUNT],
    /// What each line reads, written when its value came.
    texts: [String; ROW_COUNT],
    states: [Option<MeasureState>; ROW_COUNT],
    /// Why each line stands so, or has no value, in a sentence; empty: nothing more than what it is.
    whys: [String; ROW_COUNT],
    /// How long each reason is in `whys`: what the line is follows it.
    reasons: [usize; ROW_COUNT],
    /// Rises when what the panel or the pill reads changed.
    pub(crate) version: u64,
    language: Language,
    /// The time of each image that follows another, and the images a second it makes: a sample each,
    /// none for an image that ended a rest.
    images: LiveChart,
    rates: LiveChart,
    image_unit: ImageUnit,
    work: LiveChart,
    steps: LiveChart,
    memory: LiveChart,
    /// The number of each image of the charts of time, then of the chart of steps, the oldest
    /// first.
    image_numbers: VecDeque<u64>,
    /// The number of the last image the view was drawn in: the last of a movement, or one alone after
    /// a rest; never one the editor drew for itself since.
    last_moved: Option<u64>,
    step_numbers: VecDeque<u64>,
    /// The steps with an ink of their own, without a key while the ink is free, then the others
    /// together.
    step_list: [Step; STEPS_NAMED + 1],
    /// The time of each on the last image.
    step_times: [Option<f32>; STEPS_NAMED + 1],
    /// The longest step of the last image, by its key, and its time in milliseconds.
    slowest: Option<(String, f64)>,
    /// The last record of the history read, and the last image whose steps were: the generation of its
    /// output, whose images are numbered again, and its number.
    history_at: Option<u64>,
    steps_at: Option<(u64, u64)>,
    /// The last image the graphics card timed, by its number, and its whole time on it, in
    /// milliseconds, when it gives one; none while it gives no time.
    card_last: Option<(u64, Option<f64>)>,
    /// Whether the graphics card answers what it timed.
    card_answers: bool,
    lost_before: Option<f64>,
    at_screen_rate: bool,
    moving: bool,
    /// Whether no image of a movement was drawn since the reading before.
    still: bool,
    /// Whether the view is at rest: no image read last follows another.
    resting: bool,
    /// Whether the window is hidden: it draws nothing, and nothing is read.
    hidden: bool,
    /// Whether the last images say no delay of display.
    undelayed: bool,
    /// The times of the processor and of the card of the last reading alone, none kept of one
    /// before: only what was measured together is weighed.
    work_now: [Option<f64>; SIDES],
    /// Whether an image the reading brings follows another, as the engine says it; none when it brings
    /// none.
    followed: Option<bool>,
    /// Whether the engine measures nothing: its measures are hidden.
    pub(crate) unmeasured: bool,
    /// The readings still to find the measures shown since a person asked to see them: until then
    /// the engine is asked to measure, whatever hid them.
    wanted: u8,
    /// The most images an answer of the history holds; none when unknown.
    pub(crate) page: Option<usize>,
    /// Whether the history holds images past its last answer, cut at a page.
    pub(crate) behind: bool,
    /// The counts of the scene the triangles were last asked for, and whether they are to ask.
    scene: [Option<f64>; SCENE_COUNTS],
    pub(crate) triangles_due: bool,
    pub(crate) cause: Cause,
    sentence: String,
    /// What limited the image when the view last moved, a person stopping to read it; at rest, as the
    /// lines shown say it.
    last: Option<Cause>,
    /// What a command pointed out, and whether only the lines to watch show.
    pub(crate) focus: Option<Focus>,
    pub(crate) only_problems: bool,
    pub(crate) scroll: widgets::Scroller,
    /// The sample of a chart under the pointer, and the words that say it.
    pub(crate) pointed: Option<(Chart, usize)>,
    captions: [String; CAPTIONS],
    /// The words of the graduations of the chart being drawn.
    scale: [String; GRADUATIONS],
    /// How long the last drawing of the panel took.
    pub(crate) drawing: std::time::Duration,
    /// The words of a number being written.
    scratch: String,
}

impl Debug {
    /// Nothing read yet, its charts keeping `images` images and `readings` readings.
    pub(crate) fn new(images: u32, readings: u32) -> Self {
        let (images, readings) = (count(images), count(readings));
        let mut new = Self {
            numbers: [None; ROW_COUNT],
            words: std::array::from_fn(|_| String::new()),
            texts: std::array::from_fn(|_| String::from(NO_VALUE)),
            states: [None; ROW_COUNT],
            whys: std::array::from_fn(|_| String::new()),
            reasons: [0; ROW_COUNT],
            version: 0,
            language: Language::English,
            images: LiveChart::new(images, 1),
            rates: LiveChart::new(images, 1),
            image_unit: ImageUnit::default(),
            work: LiveChart::new(images, SIDES),
            steps: LiveChart::new(images, STEPS_NAMED + 1),
            memory: LiveChart::new(readings, SIDES),
            image_numbers: VecDeque::with_capacity(images + 1),
            last_moved: None,
            step_numbers: VecDeque::with_capacity(images + 1),
            step_list: std::array::from_fn(|_| Step::default()),
            step_times: [None; STEPS_NAMED + 1],
            slowest: None,
            history_at: None,
            steps_at: None,
            card_last: None,
            card_answers: false,
            lost_before: None,
            at_screen_rate: false,
            moving: false,
            still: false,
            resting: false,
            hidden: false,
            undelayed: false,
            work_now: [None; SIDES],
            followed: None,
            unmeasured: false,
            wanted: 0,
            page: None,
            behind: false,
            scene: [None; SCENE_COUNTS],
            triangles_due: true,
            cause: Cause::Unknown,
            sentence: String::new(),
            last: None,
            focus: None,
            only_problems: false,
            scroll: widgets::Scroller::default(),
            pointed: None,
            captions: std::array::from_fn(|_| String::new()),
            scale: std::array::from_fn(|_| String::new()),
            drawing: std::time::Duration::ZERO,
            scratch: String::new(),
        };
        new.name_steps_again();
        new.write_sentence();
        new
    }

    /// Its charts keep `images` images and `readings` readings from now: made again, empty, when
    /// they kept others.
    pub(crate) fn keep(&mut self, images: u32, readings: u32) {
        let (images, readings) = (count(images), count(readings));
        if self.images.room() != images {
            self.images = LiveChart::new(images, 1);
            self.rates = LiveChart::new(images, 1);
            self.work = LiveChart::new(images, SIDES);
            self.steps = LiveChart::new(images, STEPS_NAMED + 1);
            self.image_numbers.clear();
            self.step_numbers.clear();
            self.pointed = None;
        }
        if self.memory.room() != readings {
            self.memory = LiveChart::new(readings, SIDES);
            self.pointed = None;
        }
    }

    /// The chart of the images shows them in `unit` from now.
    pub(crate) fn show_images_in(&mut self, unit: ImageUnit) {
        if std::mem::replace(&mut self.image_unit, unit) != unit {
            self.version += 1;
        }
    }

    /// Whether the chart `chart` shows a rate, whose least value is the worst.
    pub(crate) fn is_rate(&self, chart: Chart) -> bool {
        chart == Chart::Images && self.image_unit == ImageUnit::ImagesPerSecond
    }

    /// What the screen gives, across `chart`: its rate or its time; none for a chart it bounds not.
    pub(crate) fn limit(&self, chart: Chart) -> Option<f32> {
        let limit = match chart {
            Chart::Images if self.is_rate(chart) => self.number(Row::ScreenRate),
            Chart::Images | Chart::Work => self.budget(),
            Chart::Steps | Chart::Memory => None,
        };
        shown(limit)
    }

    /// The last images, `most` at most, the oldest first: the number of each, its images a second and
    /// its time in milliseconds, none for one that ended a rest.
    pub(crate) fn last_images(
        &self,
        most: usize,
    ) -> impl Iterator<Item = (u64, Option<f32>, Option<f32>)> {
        let first = self.image_numbers.len().saturating_sub(most);
        let numbers = self.image_numbers.iter().enumerate().skip(first);
        numbers.map(|(at, number)| (*number, self.rates.value(at, 0), self.images.value(at, 0)))
    }

    /// The chart `chart`.
    pub(crate) fn chart(&self, chart: Chart) -> &LiveChart {
        match chart {
            Chart::Images if self.is_rate(chart) => &self.rates,
            Chart::Images => &self.images,
            Chart::Work => &self.work,
            Chart::Steps => &self.steps,
            Chart::Memory => &self.memory,
        }
    }

    /// The chart `section` shows, if it has one.
    pub(crate) const fn chart_of(section: Section) -> Option<Chart> {
        match section {
            Section::Image => Some(Chart::Images),
            Section::Work => Some(Chart::Work),
            Section::Steps => Some(Chart::Steps),
            Section::Memory => Some(Chart::Memory),
            Section::Scene | Section::Threads | Section::Device => None,
        }
    }

    /// What the line `row` reads.
    pub(crate) fn text(&self, row: Row) -> &str {
        &self.texts[row.rank()]
    }

    /// The number of the line `row`, in its unit; the images a second of a view at rest or of a window
    /// hidden are none.
    pub(crate) fn number(&self, row: Row) -> Option<f64> {
        self.numbers[row.rank()].filter(|_| !self.rests(row))
    }

    /// Whether the line `row` reads that no image is drawn: the view at rest, or its window hidden.
    fn rests(&self, row: Row) -> bool {
        row == Row::Rate && self.idle() && self.numbers[row.rank()].is_some()
    }

    /// Whether no image is drawn: the view is at rest, or its window hidden. The measures are those of
    /// the last images.
    const fn idle(&self) -> bool {
        self.resting || self.hidden
    }

    /// What says that no image is drawn: in the line of the images a second, then in a sentence.
    const fn idle_words(&self) -> (Label, Label) {
        if self.hidden {
            (Label::DebugPaused, Label::DebugLimitHidden)
        } else {
            (Label::DebugResting, Label::DebugLimitStill)
        }
    }

    /// The window is `hidden`, or seen again: said at once, as nothing is read while it is. Hidden, the
    /// view is at rest: seen again, it stays so until an image follows another.
    pub(crate) fn hide(&mut self, hidden: bool) {
        if std::mem::replace(&mut self.hidden, hidden) != hidden {
            (self.resting, self.followed) = (true, None);
            self.judge();
        }
    }

    /// Whether the time of the last image of the movement on the graphics card is still to come: the card gives it a few
    /// images after the image itself.
    pub(crate) fn awaits_card(&self) -> bool {
        self.card_answers
            && self
                .last_moved
                .is_some_and(|last| self.card_last.is_none_or(|(timed, _)| timed != last))
    }

    /// Why the line of rank `row` stands as it does, or has no value, when there is more to say than
    /// what it is.
    pub(crate) fn why(&self, row: u8) -> Option<&str> {
        let rank = usize::from(row);
        let why = self.whys.get(rank)?.get(..self.reasons[rank])?;
        (!why.is_empty()).then_some(why)
    }

    /// The name of the line of rank `row`, and why it stands so followed by what it is, for its bubble;
    /// none when there is no reason to give.
    pub(crate) fn explained(&self, row: u8) -> Option<(&str, &str)> {
        self.why(row)?;
        let name = Row::of_rank(row)?.name.text(self.language);
        Some((name, self.whys[usize::from(row)].as_str()))
    }

    /// The round values of the scale of `chart` drawn as `spec` says, their words kept for
    /// [`Self::scale`]. No allocation once grown.
    pub(crate) fn graduate(
        &mut self,
        chart: Chart,
        spec: &ChartSpec<'_>,
    ) -> [Option<f32>; GRADUATIONS] {
        let (unit, thousand) = match chart {
            Chart::Images if self.is_rate(chart) => (Unit::ImagesPerSecond, MILLI),
            Chart::Images | Chart::Work | Chart::Steps => (Unit::Millis, MILLI),
            Chart::Memory => (Unit::Bytes, KIBI),
        };
        let values = self.chart(chart).graduations(spec, thousand);
        // Whole numbers when the first is one, the others being its multiples.
        let whole = values[0].is_none_or(|step| step.fract() == 0.0);
        let decimals = if whole { 0 } else { TIME_DECIMALS };
        for (words, value) in self.scale.iter_mut().zip(values) {
            words.clear();
            if let Some(value) = value {
                write_measure(words, unit, f64::from(value), (decimals, self.language));
            }
        }
        values
    }

    /// The words of the graduations of the chart last graduated ([`Self::graduate`]).
    pub(crate) fn scale(&self) -> &[String] {
        &self.scale
    }

    /// Whether the line `row` has a value.
    pub(crate) fn known(&self, row: Row) -> bool {
        self.number(row).is_some() || !self.words[row.rank()].is_empty()
    }

    /// How the line `row` stands, when that is said of it.
    pub(crate) fn state(&self, row: Row) -> Option<MeasureState> {
        self.states[row.rank()]
    }

    /// Whether the line `row` is to watch, or past its bound.
    pub(crate) fn in_trouble(&self, row: Row) -> bool {
        matches!(
            self.state(row),
            Some(MeasureState::Watch | MeasureState::Bad)
        )
    }

    /// The sentence that says what limits the image.
    pub(crate) fn sentence(&self) -> &str {
        &self.sentence
    }

    /// The time the screen gives an image, in milliseconds.
    pub(crate) fn budget(&self) -> Option<f64> {
        self.number(Row::ScreenRate)
            .filter(|rate| *rate > 0.0)
            .map(|rate| MILLI / rate)
    }

    /// What the history of the images is asked from: the last record read.
    pub(crate) fn history_at(&self) -> Option<u64> {
        self.history_at
    }

    /// Whether what never changes while the engine runs (its graphics card) was read.
    pub(crate) fn device_known(&self) -> bool {
        self.known(Row::CardName)
    }

    /// The language its lines are written in.
    pub(crate) fn language(&self) -> Language {
        self.language
    }

    /// Takes the language of the window: every line is written again when it changed.
    pub(crate) fn speak(&mut self, language: Language) {
        if self.language == language {
            return;
        }
        self.language = language;
        self.name_steps_again();
        self.write_slowest();
        for spec in &ROWS {
            self.write(spec.row);
        }
        self.write_whys();
        self.write_sentence();
        self.version += 1;
    }

    /// Gives the line `row` the number `number`; none: it is absent.
    fn set(&mut self, row: Row, number: Option<f64>) {
        self.numbers[row.rank()] = number.filter(|number| number.is_finite());
        self.write(row);
    }

    /// Gives a line of time its number when one came: a view that stopped keeps its last.
    fn set_last(&mut self, row: Row, number: Option<f64>) {
        if number.is_some() {
            self.set(row, number);
        }
    }

    /// Gives the line `row` its words; empty: it is absent.
    fn say(&mut self, row: Row, words: &str) {
        let held = &mut self.words[row.rank()];
        if held != words {
            held.clear();
            held.push_str(words);
        }
        self.write(row);
    }

    /// Writes what the line `row` reads; the version rises when it changed.
    fn write(&mut self, row: Row) {
        let mut out = std::mem::take(&mut self.scratch);
        out.clear();
        let rank = row.rank();
        match (ROWS[rank].unit, self.numbers[rank]) {
            _ if self.rests(row) => out.push_str(self.idle_words().0.text(self.language)),
            (Unit::Words, _) if !self.words[rank].is_empty() => out.push_str(&self.words[rank]),
            (_, Some(number)) => write_number(&mut out, ROWS[rank].unit, number, self.language),
            _ => out.push_str(NO_VALUE),
        }
        let shown = &mut self.texts[rank];
        if *shown != out {
            shown.clear();
            shown.push_str(&out);
            self.version += 1;
        }
        self.scratch = out;
    }

    /// The cost of a reading and of the last drawing of the panel, in milliseconds.
    pub(crate) fn cost(&mut self, millis: f64) {
        self.set(Row::OwnCost, Some(millis));
    }

    /// Takes the answer `result` of the command `command`: the one place that knows the names of
    /// the fields of the engine. What an answer does not hold is absent.
    pub(crate) fn take(&mut self, command: &str, result: &Value) {
        if self.cause == Cause::Stopped {
            // It answers: it serves again.
            self.cause = Cause::Unknown;
        }
        match command {
            rows::MEASURES => self.take_measures(result),
            rows::HISTORY => self.take_history(result),
            rows::TIMING => self.take_steps(result),
            rows::PRESENT => self.take_present(result),
            rows::CARD_MEMORY => {
                self.set(
                    Row::CardBudget,
                    number_in(result, "budget_bytes").filter(|b| *b > 0.0),
                );
                // What the system says is used, else what the engine took.
                let taken =
                    number_in(result, "used_bytes").or_else(|| number_in(result, "taken_bytes"));
                self.set(Row::CardMemory, taken);
                self.set(Row::Textures, number_in(result, "textures"));
                self.set(Row::Buffers, number_in(result, "buffers"));
                let pressure = result["pressure"].as_str().unwrap_or_default();
                self.states[Row::CardMemory.rank()] = match pressure {
                    "" => None,
                    PRESSURE_CRITICAL => Some(MeasureState::Bad),
                    PRESSURE_WARNING => Some(MeasureState::Watch),
                    _ => Some(MeasureState::Good),
                };
            }
            rows::RENDER => {
                self.set(Row::Objects, number_in(result, "instances"));
                let waiting = number_in(result, "mesh_pending");
                self.set(Row::Building, waiting);
                let scene = SCENE_FIELDS.map(|name| number_in(result, name));
                self.triangles_due |= self.scene != scene;
                self.scene = scene;
            }
            rows::MESHES => {
                let triangles = result["meshes"].as_array().map(|meshes| {
                    meshes
                        .iter()
                        .filter_map(|mesh| {
                            Some(number_in(mesh, "triangles")? * number_in(mesh, "users")?)
                        })
                        .fold(0.0, |sum, one| sum + one)
                });
                self.set(Row::Triangles, triangles);
                self.triangles_due = false;
            }
            rows::GRAPH => {
                let fault = first_of(result, "outputs")
                    .and_then(|output| output["counts"]["last_fault_code"].as_str())
                    .unwrap_or_default()
                    .to_owned();
                self.states[Row::Fault.rank()] = (!fault.is_empty()).then_some(MeasureState::Watch);
                self.say(Row::Fault, &fault);
            }
            rows::TASKS => {
                self.set(Row::Workers, number_in(result, "live_workers"));
                let asleep = ["frame_asleep", "service_asleep"].map(|name| number_in(result, name));
                self.set(
                    Row::Asleep,
                    asleep[0].zip(asleep[1]).map(|(one, two)| one + two),
                );
            }
            rows::ADAPTERS => {
                let adapters = result["adapters"].as_array();
                let opened = adapters.and_then(|adapters| {
                    adapters
                        .iter()
                        .find(|one| one["opened"] == Value::Bool(true))
                        .or_else(|| adapters.first().filter(|_| adapters.len() == 1))
                });
                if let Some(card) = opened {
                    self.say(Row::CardName, card["name"].as_str().unwrap_or_default());
                    self.say(Row::Api, card["api"].as_str().unwrap_or_default());
                }
            }
            _ => {}
        }
    }

    /// A reading begins, `still` when no image of a movement was drawn since the one before.
    pub(crate) fn begin(&mut self, still: bool) {
        self.still = still;
        self.followed = None;
    }

    /// The engine stopped, or there is none: nothing it said holds any more, and the panel says why.
    /// Read again from the start once it answers.
    pub(crate) fn stop(&mut self) {
        if self.cause == Cause::Stopped {
            return;
        }
        let new = Self::new(count_back(&self.images), count_back(&self.memory));
        let old = std::mem::replace(self, new);
        self.language = old.language;
        self.image_unit = old.image_unit;
        (self.focus, self.only_problems) = (old.focus, old.only_problems);
        (self.scroll, self.wanted) = (old.scroll, old.wanted);
        self.hidden = old.hidden;
        self.version = old.version + 1;
        self.cause = Cause::Stopped;
        self.name_steps_again();
        self.write_whys();
        self.write_sentence();
    }

    /// The section that shows what limits the image; of a view that is still, what limited it.
    pub(crate) fn section(&self) -> Section {
        match self.cause {
            Cause::Still => self.last.unwrap_or(Cause::Still).section(),
            cause => cause.section(),
        }
    }

    /// What limited the image when the view last moved.
    pub(crate) const fn last_cause(&self) -> Option<Cause> {
        self.last
    }

    /// A person asked to see the measures.
    pub(crate) fn want(&mut self) {
        self.wanted = SEEN_SHOWN;
    }

    /// Whether the engine is to be asked to measure, its measures hidden while the panel is `open`
    /// or since a person asked them.
    pub(crate) fn to_measure(&self, open: bool) -> bool {
        self.unmeasured && (open || self.wanted > 0)
    }

    /// A reading ended: its verdict, and whether the measures asked are shown.
    pub(crate) fn end(&mut self) {
        if !self.unmeasured {
            self.wanted = self.wanted.saturating_sub(1);
        }
        self.judge();
    }

    /// Keeps pointed the sample the person reads when `charts` took samples, `taken` counting those
    /// held before with those that came: it slides with its chart, let go once past its start.
    fn slide(&mut self, charts: &[Chart], taken: usize) {
        if let Some((chart, sample)) = self.pointed.filter(|(on, _)| charts.contains(on)) {
            let lost = taken.saturating_sub(self.chart(chart).room());
            self.pointed = sample.checked_sub(lost).map(|sample| (chart, sample));
        }
    }

    /// The engine refused `command`: the lines its answer fills have no value any more.
    pub(crate) fn refused(&mut self, command: &str) {
        for row in filled_by(command) {
            let rank = row.rank();
            self.words[rank].clear();
            self.states[rank] = None;
            self.set(*row, None);
        }
        match command {
            rows::MEASURES => self.unmeasured_now(),
            rows::HISTORY => {
                // Nothing says it any more: the measures are weighed as they are.
                self.followed = Some(true);
                self.behind = false;
                self.undelayed = false;
                self.last_moved = None;
            }
            // Its time never comes: nothing waits for it.
            rows::TIMING => {
                self.card_answers = false;
                self.card_last = None;
            }
            _ => {}
        }
    }

    /// Nothing measured by the last reading: the view moves no more, as far as it says, and what limited
    /// its last movement stays as it was said.
    fn unmeasured_now(&mut self) {
        self.moving = false;
        self.work_now = [None; SIDES];
    }

    /// Takes what the measures of the window say: the figures of the panel the engine draws.
    fn take_measures(&mut self, result: &Value) {
        let unmeasured = result["visible"] == Value::Bool(false);
        self.version += u64::from(unmeasured != self.unmeasured);
        self.unmeasured = unmeasured;
        let Some(window) = first_of(result, "windows") else {
            self.unmeasured_now();
            return;
        };
        let rate = number_in(window, "fps");
        self.moving = rate.is_some();
        if rate.is_some() {
            self.at_screen_rate = window["at_screen_rate"] == Value::Bool(true);
        }
        self.set_last(Row::Rate, rate);
        self.set_last(Row::ScreenRate, number_in(window, "screen_hz"));
        self.set_last(Row::ImageTime, millis_in(window, "mean_ns"));
        self.set_last(Row::WorstTime, millis_in(window, "worst_ns"));
        self.work_now = [millis_in(window, "cpu_ns"), millis_in(window, "gpu_ns")];
        self.set_last(Row::Processor, self.work_now[0]);
        let held = [
            number_in(window, "ram_bytes"),
            number_in(window, "gpu_bytes"),
        ];
        self.set(Row::ProcessMemory, held[0]);
        if held.iter().any(Option::is_some) {
            // A chart of sizes: their f32 is exact to a few bytes in a million.
            let before = self.memory.len();
            self.memory
                .push(&held.map(|size| size.map(|size| size as f32)));
            self.slide(&[Chart::Memory], before + 1);
        }
        let words = size_words(window, "width_px", "height_px").unwrap_or_default();
        self.say(Row::Size, &words);
    }

    /// Takes the images that came since the last reading.
    fn take_history(&mut self, result: &Value) {
        let Some(images) = result["images"].as_array() else {
            return;
        };
        let held = self.images.len();
        for image in images {
            // The time since the image before is that of this image only when it follows it.
            let follows = image["after_rest"] != Value::Bool(true);
            let period = millis_in(image, "period_ns").filter(|period| follows && *period > 0.0);
            self.followed = Some(self.followed == Some(true) || period.is_some());
            let number = whole_in(image, "image").unwrap_or_default();
            // One the view was drawn in, even alone after a rest: a command changed what it shows.
            if image["aside"] != Value::Bool(true) {
                self.last_moved = Some(number);
            }
            self.images.push(&[shown(period)]);
            self.rates
                .push(&[shown(period.map(|period| MILLI / period))]);
            let work = [millis_in(image, "cpu_ns"), millis_in(image, "gpu_ns")];
            self.work.push(&work.map(shown));
            keep_number(&mut self.image_numbers, self.images.room(), number);
        }
        self.behind = self.page.is_some_and(|page| images.len() >= page.max(1));
        if !images.is_empty() {
            self.slide(&[Chart::Images, Chart::Work], held + images.len());
            self.version += 1;
        }
        if let Some(last) = images.last() {
            let delay = millis_in(last, "delay_ns");
            self.undelayed = delay.is_none();
            self.set(Row::Delay, delay);
        }
        if let Some(last) = whole_in(result, "last") {
            self.history_at = Some(last);
        }
    }

    /// Takes the steps of the images read on the graphics card.
    fn take_steps(&mut self, result: &Value) {
        let Some(images) = result["images"].as_array() else {
            return;
        };
        self.card_answers = true;
        // Up to the last image of the view the history told: those the editor draws since, to show these
        // very measures or for a command, are of the interface alone.
        let last = self.last_moved;
        // The oldest first, those read already left out.
        let mut fresh: Vec<&Value> = images
            .iter()
            .filter(|image| {
                // An image the answer was cut in has lost its first steps.
                image["complete"] != Value::Bool(false)
                    && place_of_image(image)
                        .filter(|(_, number)| last.is_none_or(|last| *number <= last))
                        .is_some_and(|place| self.steps_at.is_none_or(|at| place > at))
            })
            .collect();
        fresh.sort_by_key(|image| place_of_image(image));
        for image in fresh {
            self.card_last =
                place_of_image(image).map(|(_, number)| (number, millis_in(image, "gpu_ns")));
            let passes = steps_of(image);
            if passes.is_empty() {
                continue;
            }
            // The passes of one step are one.
            let mut steps: Vec<(&str, f64)> = Vec::with_capacity(passes.len());
            for (pass, millis) in &passes {
                let key = steps::key_of(pass);
                match steps.iter_mut().find(|(known, _)| *known == key) {
                    Some((_, sum)) => *sum += millis,
                    None => steps.push((key, *millis)),
                }
            }
            self.name_steps(&steps);
            let mut times = [None; STEPS_NAMED + 1];
            for (key, millis) in &steps {
                // A time in milliseconds: its f32 is exact to the nanosecond.
                *times[self.place_of(key)].get_or_insert(0.0) += *millis as f32;
            }
            for step in &mut self.step_list {
                step.passes.clear();
            }
            for (pass, _) in &passes {
                let place = self.place_of(steps::key_of(pass));
                let held = &mut self.step_list[place].passes;
                if !held.is_empty() {
                    held.push_str(", ");
                }
                held.push_str(pass);
            }
            let held = self.steps.len();
            self.steps.push(&times);
            self.slide(&[Chart::Steps], held + 1);
            self.step_times = times;
            self.steps_at = place_of_image(image);
            keep_number(
                &mut self.step_numbers,
                self.steps.room(),
                self.steps_at.unwrap_or_default().1,
            );
            self.slowest = steps
                .into_iter()
                .max_by(|(_, one), (_, other)| one.total_cmp(other))
                .map(|(key, millis)| (key.to_owned(), millis));
            self.version += 1;
        }
        self.write_slowest();
    }

    /// Writes the line of the slowest step: its name and its time.
    fn write_slowest(&mut self) {
        let mut words = String::new();
        if let Some((key, millis)) = &self.slowest {
            steps::write_name(&mut words, key, self.language);
            words.push_str(" · ");
            write_number(&mut words, Unit::Millis, *millis, self.language);
        }
        self.say(Row::SlowestStep, &words);
    }

    /// The place of the step `key` among those with an ink of their own; past them, the others'.
    fn place_of(&self, key: &str) -> usize {
        self.step_list[..STEPS_NAMED]
            .iter()
            .position(|known| known.key == key)
            .unwrap_or(STEPS_NAMED)
    }

    /// Gives an ink to the steps of `steps`, the longest first, while one is free: a step keeps
    /// its own from then on.
    fn name_steps(&mut self, steps: &[(&str, f64)]) {
        while let Some(free) = self.step_list[..STEPS_NAMED]
            .iter()
            .position(|step| step.key.is_empty())
        {
            let longest = steps
                .iter()
                .filter(|(key, _)| self.place_of(key) == STEPS_NAMED)
                .max_by(|(_, one), (_, other)| one.total_cmp(other));
            let Some((key, _)) = longest else {
                return;
            };
            let step = &mut self.step_list[free];
            step.key.push_str(key);
            steps::write_name(&mut step.name, key, self.language);
        }
    }

    /// Writes the name of every step again, in the language of the window.
    fn name_steps_again(&mut self) {
        let language = self.language;
        for step in &mut self.step_list {
            step.name.clear();
            steps::write_name(&mut step.name, &step.key, language);
        }
        self.step_list[STEPS_NAMED]
            .name
            .push_str(Label::DebugOtherSteps.text(language));
    }

    /// The steps of the last image, in the order of their inks, the others last: each with its time
    /// in milliseconds, « none » when that image had not it.
    pub(crate) fn steps_shown(&self) -> impl Iterator<Item = (u8, &Step, Option<f32>)> {
        self.step_list
            .iter()
            .zip(self.step_times)
            .zip(0_u8..)
            .map(|((step, millis), place)| (place, step, millis))
            .filter(|(place, step, millis)| {
                if usize::from(*place) == STEPS_NAMED {
                    millis.is_some()
                } else {
                    !step.key.is_empty()
                }
            })
    }

    /// The step of place `place` among [`Self::steps_shown`].
    pub(crate) fn step(&self, place: u8) -> Option<&Step> {
        self.step_list.get(usize::from(place))
    }

    /// The arguments that write the last image of the window measured in a file of the project,
    /// `surfaces` being the answer of `gpu.surface.list`; none while no window showed an image.
    fn capture_args(&self, surfaces: &Value) -> Option<String> {
        let size = &self.words[Row::Size.rank()];
        let shown = |surface: &&Value| {
            surface["target"] == "window"
                && surface["output"].as_str().is_some_and(|o| !o.is_empty())
        };
        let measured = |surface: &&Value| {
            size_words(surface, "width", "height").is_some_and(|words| words == *size)
        };
        let surfaces = surfaces["surfaces"].as_array()?;
        let mut windows = surfaces.iter().filter(shown);
        let surface = windows.clone().find(measured).or_else(|| windows.next())?;
        let image = self.image_numbers.back().copied().unwrap_or_default();
        let path = format!("project:capture-{image}.png");
        Some(serde_json::json!({"surface": surface["handle"], "path": path}).to_string())
    }

    /// Takes what the display says of the images it was given.
    fn take_present(&mut self, result: &Value) {
        let Some(output) = first_of(result, "outputs") else {
            return;
        };
        let lost: f64 = output["lost"].as_array().map_or(0.0, |lost| {
            // From zero: the sum of no number is minus zero, which would be written so.
            lost.iter()
                .filter_map(|one| number_in(one, "count"))
                .fold(0.0, |sum, one| sum + one)
        });
        // Images lost since the last reading are to watch; those lost before are neither well nor
        // badly.
        self.states[Row::Lost.rank()] = match self.lost_before {
            Some(before) if lost > before => Some(MeasureState::Watch),
            _ if lost > 0.0 => None,
            _ => Some(MeasureState::Good),
        };
        self.lost_before = Some(lost);
        self.set(Row::Lost, Some(lost));
        self.set(Row::InFlight, number_in(output, "in_flight"));
        self.say(Row::Mode, output["mode"].as_str().unwrap_or_default());
    }

    /// Says how the times stand against what the screen gives an image, and what limits it. An engine
    /// that stopped stays said so until it answers.
    fn judge(&mut self) {
        if self.cause == Cause::Stopped {
            return;
        }
        // A reading that ends a movement may still bring its last images: the view is at rest all the
        // same, and nothing is read any more to say so later. One that brings no image tells nothing
        // new: a view at rest stays so.
        self.resting = self.still || self.followed.map_or(self.resting, |follows| !follows);
        self.write(Row::Rate);
        // In a movement, the mean of its images; at rest, the time of the last one, whose steps are shown
        // beside: one image, whatever the line read.
        let card = self
            .card_last
            .filter(|_| self.resting)
            .and_then(|(_, millis)| millis)
            .or(self.work_now[1]);
        self.set_last(Row::Card, card);
        let chart = theme::chart();
        let budget = self.budget();
        let against = |millis: Option<f64>, bounds| {
            Some(match Budget::at(millis? / budget?, bounds) {
                Budget::Within => MeasureState::Good,
                Budget::Near => MeasureState::Watch,
                Budget::Over => MeasureState::Bad,
            })
        };
        let work = (chart.readout_near_budget, chart.readout_over_budget);
        for row in [Row::Processor, Row::Card] {
            self.states[row.rank()] = against(self.number(row), work);
        }
        // An image on time lasts the period of the screen: late past its share of it.
        let late = chart.readout_late_periods;
        let time = if self.at_screen_rate {
            self.number(Row::ImageTime).map(|_| MeasureState::Good)
        } else {
            against(self.number(Row::ImageTime), (1.0, late))
        };
        self.states[Row::ImageTime.rank()] = time;
        self.states[Row::Rate.rank()] = time.filter(|_| self.known(Row::Rate));
        self.states[Row::WorstTime.rank()] = against(self.number(Row::WorstTime), (late, late));
        // The measures are of the last movement: nothing is slow in a view at rest, nor in a window
        // hidden.
        if self.idle() {
            for row in TIMES {
                self.states[row.rank()] = None;
            }
        }
        let over = chart.readout_over_budget;
        // At rest, the lines shown are weighed, so that the sentence says what they say.
        let [processor, card] = if self.resting {
            [Row::Processor, Row::Card].map(|row| self.number(row))
        } else {
            self.work_now
        };
        let read = Measures {
            moving: self.moving && !self.resting,
            at_screen_rate: self.at_screen_rate,
            processor,
            card,
            budget,
            memory_short: self.state(Row::CardMemory) == Some(MeasureState::Bad),
        };
        let cause = Cause::of(read, over);
        match cause {
            Cause::Still if self.last.is_some() => {
                // The last image may have been late in a movement that kept the rate of the screen.
                let late = card
                    .zip(budget)
                    .is_some_and(|(card, budget)| card > budget * over);
                let read = Measures {
                    moving: true,
                    at_screen_rate: self.at_screen_rate && !late,
                    ..read
                };
                self.last = Some(Cause::of(read, over));
            }
            Cause::Nothing | Cause::Card | Cause::Processor | Cause::Both | Cause::Display => {
                self.last = Some(cause);
            }
            Cause::Unknown | Cause::Stopped | Cause::Still | Cause::Hidden | Cause::Memory => {}
        }
        self.cause = if self.hidden { Cause::Hidden } else { cause };
        self.write_whys();
        self.write_sentence();
    }

    /// Writes why each line stands as it does, or has no value.
    fn write_whys(&mut self) {
        let mut whys = std::mem::take(&mut self.whys);
        let mut time = std::mem::take(&mut self.scratch);
        let language = self.language;
        time.clear();
        write_time(&mut time, shown(self.budget()), language);
        self.reasons = [0; ROW_COUNT];
        for (why, spec) in whys.iter_mut().zip(&ROWS) {
            why.clear();
            let row = spec.row;
            let trouble = self.state(row).filter(|_| self.in_trouble(row));
            let timed = TIMES.contains(&row);
            // What the screen gives, in the unit of the line.
            let given = if row == Row::Rate {
                self.text(Row::ScreenRate)
            } else {
                time.as_str()
            };
            let (says, values): (_, [&str; REASONS]) = match trouble {
                _ if self.cause == Cause::Stopped => (Label::EngineStopped, ["", ""]),
                _ if timed && self.idle() => (self.idle_words().1, ["", ""]),
                Some(MeasureState::Bad) if timed => (Label::DebugTooSlow, [self.text(row), given]),
                Some(_) if timed => (Label::DebugNearLimit, [self.text(row), given]),
                Some(_) if row == Row::CardMemory => (
                    Label::DebugLimitMemory,
                    [self.text(row), self.text(Row::CardBudget)],
                ),
                Some(_) if row == Row::Lost => (Label::DebugLostNow, [self.text(row), ""]),
                _ if row == Row::Delay && self.undelayed => (Label::DebugNoDelay, ["", ""]),
                _ => continue,
            };
            labels::fill(why, says.text(language), &values);
            self.reasons[row.rank()] = why.len();
            why.push(' ');
            why.push_str(spec.says.text(language));
        }
        self.scratch = time;
        self.whys = whys;
    }

    /// Writes the sentence that says what limits the image; of a view at rest, that it is, then what
    /// limited it.
    fn write_sentence(&mut self) {
        let mut out = std::mem::take(&mut self.scratch);
        out.clear();
        self.say_cause(&mut out, self.cause);
        if let Some(last) = self.last.filter(|_| self.cause == Cause::Still) {
            out.push(' ');
            self.say_cause(&mut out, last);
        }
        if out != self.sentence {
            self.version += 1;
            std::mem::swap(&mut out, &mut self.sentence);
        }
        self.scratch = out;
    }

    /// Writes in `out` that `cause` limits the image, with the values the lines show and, for the
    /// graphics card, its slowest step.
    fn say_cause(&self, out: &mut String, cause: Cause) {
        // The images a second of a view at rest are no number: the rate of the screen it kept, or the
        // time of its images, stand for them.
        let (kept, waited) = if self.resting {
            (Row::ScreenRate, Row::ImageTime)
        } else {
            (Row::Rate, Row::Rate)
        };
        let (says, values): (_, [&str; REASONS]) = match cause {
            Cause::Unknown => (Label::DebugLimitUnknown, ["", ""]),
            Cause::Stopped => (Label::EngineStopped, ["", ""]),
            Cause::Still => (Label::DebugLimitStill, ["", ""]),
            Cause::Hidden => (Label::DebugLimitHidden, ["", ""]),
            Cause::Nothing => (Label::DebugLimitNothing, [self.text(kept), ""]),
            Cause::Display => (Label::DebugLimitDisplay, [self.text(waited), ""]),
            Cause::Card => (
                Label::DebugLimitCard,
                [self.text(Row::Card), self.text(Row::SlowestStep)],
            ),
            Cause::Processor => (Label::DebugLimitProcessor, [self.text(Row::Processor), ""]),
            Cause::Both => (
                Label::DebugLimitBoth,
                [self.text(Row::Processor), self.text(Row::Card)],
            ),
            Cause::Memory => (
                Label::DebugLimitMemory,
                [self.text(Row::CardMemory), self.text(Row::CardBudget)],
            ),
        };
        labels::fill(out, says.text(self.language), &values);
    }

    /// Points the sample of `chart` under the pointer, or none; whether that changed.
    pub(crate) fn point(&mut self, pointed: Option<(Chart, usize)>) -> bool {
        let changed = self.pointed != pointed;
        self.pointed = pointed;
        changed
    }

    /// The words under `chart`: the image pointed, its images a second and its time (or that it ended a
    /// rest), its work, then its steps, « -- » for what it has not; else what the line across it stands
    /// for. No allocation once grown.
    pub(crate) fn captions(&mut self, chart: Chart) -> &[String; CAPTIONS] {
        let mut captions = std::mem::take(&mut self.captions);
        for caption in &mut captions {
            caption.clear();
        }
        let language = self.language;
        let pointed = self
            .pointed
            .filter(|(on, _)| *on == chart)
            .map(|(_, sample)| sample);
        let [first, second] = &mut captions;
        match (chart, pointed) {
            (Chart::Images | Chart::Work, Some(sample)) => {
                let number = self.image_numbers.get(sample).copied();
                self.say_image(first, number);
                first.push_str(" · ");
                match (self.rates.value(sample, 0), self.images.value(sample, 0)) {
                    (Some(rate), time @ Some(_)) => {
                        write_number(first, Unit::ImagesPerSecond, f64::from(rate), language);
                        say_time(first, "", time, language);
                    }
                    _ => first.push_str(Label::DebugResting.text(language)),
                }
                for (series, name) in [Label::DebugProcessor, Label::DebugCard].iter().enumerate() {
                    let time = self.work.value(sample, series);
                    say_time(first, name.text(language), time, language);
                }
                let steps = number
                    .and_then(|number| self.step_numbers.iter().position(|known| *known == number));
                self.say_steps(second, steps);
            }
            (Chart::Steps, Some(sample)) => {
                self.say_image(first, self.step_numbers.get(sample).copied());
                self.say_steps(second, Some(sample));
            }
            (Chart::Images, None) if self.is_rate(chart) => {
                first.push_str(Label::DebugScreenLine.text(language));
                first.push(' ');
                first.push_str(self.text(Row::ScreenRate));
            }
            (Chart::Images, None) => {
                let budget = self.limit(chart);
                say_time(first, Label::DebugBudget.text(language), budget, language);
            }
            (Chart::Memory, Some(sample)) => {
                let series = [Label::DebugRam, Label::DebugCardMemory];
                for (series, name) in series.iter().enumerate() {
                    if !first.is_empty() {
                        first.push_str(" · ");
                    }
                    first.push_str(name.text(language));
                    first.push(' ');
                    match self.memory.value(sample, series) {
                        Some(size) => write_number(first, Unit::Bytes, f64::from(size), language),
                        None => first.push_str(NO_VALUE),
                    }
                }
            }
            (Chart::Work | Chart::Steps | Chart::Memory, None) => {
                first.push_str(Label::DebugPointHint.text(language));
            }
        }
        self.captions = captions;
        &self.captions
    }

    /// Writes the name of the image `number` into `out`.
    fn say_image(&self, out: &mut String, number: Option<u64>) {
        out.push_str(Label::DebugImage.text(self.language));
        out.push(' ');
        match number {
            Some(number) => {
                let _ = write!(out, "{number}");
            }
            None => out.push_str(NO_VALUE),
        }
    }

    /// Writes the steps of the sample `sample` of their chart into `out`.
    fn say_steps(&self, out: &mut String, sample: Option<usize>) {
        out.push_str(Label::DebugSectionSteps.text(self.language));
        out.push_str(" : ");
        let start = out.len();
        for (series, step) in self.step_list.iter().enumerate() {
            let time = sample.and_then(|sample| self.steps.value(sample, series));
            if time.is_some() {
                if out.len() > start {
                    out.push_str(" · ");
                }
                out.push_str(&step.name);
                out.push(' ');
                write_time(out, time, self.language);
            }
        }
        if out.len() == start {
            out.push_str(NO_VALUE);
        }
    }
}

/// Fixed (format): the words the engine says the memory of a graphics card runs short with.
const PRESSURE_WARNING: &str = "warning";
/// Fixed (format): as [`PRESSURE_WARNING`], when nearly nothing is left.
const PRESSURE_CRITICAL: &str = "critical";

/// Fixed (structure): the counts of a scene its triangles hang on.
const SCENE_COUNTS: usize = 3;
/// Fixed (format): those counts, as `render.status` names them.
const SCENE_FIELDS: [&str; SCENE_COUNTS] = ["instances", "mesh_pending", "meshes_building"];

/// The lines the answer of `command` fills.
fn filled_by(command: &str) -> &'static [Row] {
    match command {
        rows::MEASURES => &[
            Row::Rate,
            Row::ScreenRate,
            Row::ImageTime,
            Row::WorstTime,
            Row::Processor,
            Row::Card,
            Row::ProcessMemory,
            Row::Size,
        ],
        rows::HISTORY => &[Row::Delay],
        rows::TIMING => &[Row::SlowestStep],
        rows::PRESENT => &[Row::Lost, Row::InFlight, Row::Mode],
        rows::CARD_MEMORY => &[
            Row::CardMemory,
            Row::CardBudget,
            Row::Textures,
            Row::Buffers,
        ],
        rows::RENDER => &[Row::Objects, Row::Building],
        rows::MESHES => &[Row::Triangles],
        rows::GRAPH => &[Row::Fault],
        rows::TASKS => &[Row::Workers, Row::Asleep],
        rows::ADAPTERS => &[Row::CardName, Row::Api],
        _ => &[],
    }
}

/// The passes of `image` that make up its time: those of the outermost level that has several, each
/// its name and its time in milliseconds.
fn steps_of(image: &Value) -> Vec<(&str, f64)> {
    let Some(ranges) = image["ranges"].as_array() else {
        return Vec::new();
    };
    let at = |depth: u64| {
        ranges
            .iter()
            .filter(move |range| whole_in(range, "depth") == Some(depth))
    };
    let deepest = ranges
        .iter()
        .filter_map(|range| whole_in(range, "depth"))
        .max()
        .unwrap_or_default();
    let level = (0..=deepest)
        .find(|depth| at(*depth).nth(1).is_some())
        .or_else(|| (0..=deepest).find(|depth| at(*depth).next().is_some()));
    level.map_or_else(Vec::new, |level| {
        at(level)
            .filter_map(|range| {
                let span = number_in(range, "end_ns")? - number_in(range, "begin_ns")?;
                let millis =
                    millis_in(range, "gpu_ns").unwrap_or(span / t3dd_base::NS_PER_MS as f64);
                Some((range["label"].as_str()?, millis))
            })
            .collect()
    })
}

/// Where `image` stands among those of `gpu.timing.get`: the generation of its output, then its number,
/// which starts again with each.
fn place_of_image(image: &Value) -> Option<(u64, u64)> {
    let generation = whole_in(image, "generation").unwrap_or_default();
    Some((generation, whole_in(image, "image")?))
}

/// The samples `chart` keeps, as [`Debug::new`] takes them.
fn count_back(chart: &LiveChart) -> u32 {
    u32::try_from(chart.room()).unwrap_or(u32::MAX)
}

/// A count of samples as the charts take it.
fn count(samples: u32) -> usize {
    usize::try_from(samples).unwrap_or(usize::MAX)
}

/// Keeps `number` at the end of `numbers`, `room` at most.
fn keep_number(numbers: &mut VecDeque<u64>, room: usize, number: u64) {
    if numbers.len() >= room {
        numbers.pop_front();
    }
    numbers.push_back(number);
}

/// The size `value` gives in its fields `width` and `height`, in words.
fn size_words(value: &Value, width: &str, height: &str) -> Option<String> {
    let (width, height) = number_in(value, width).zip(number_in(value, height))?;
    Some(format!("{width} × {height}"))
}

/// The first of the list `name` of `value`.
fn first_of<'v>(value: &'v Value, name: &str) -> Option<&'v Value> {
    value[name].as_array()?.first()
}

/// The whole number `name` of `value`: a number, or its digits in words, as the engine writes one of 64
/// bits.
fn whole_in(value: &Value, name: &str) -> Option<u64> {
    let field = &value[name];
    field
        .as_u64()
        .or_else(|| field.as_str().and_then(|words| words.parse().ok()))
}

/// The number `name` of `value`: a number, or its digits in words (a whole number past what every
/// reader of JSON holds).
fn number_in(value: &Value, name: &str) -> Option<f64> {
    let field = &value[name];
    field
        .as_f64()
        .or_else(|| field.as_str().and_then(|words| words.parse().ok()))
}

/// The time `name` of `value`, given in nanoseconds, in milliseconds.
fn millis_in(value: &Value, name: &str) -> Option<f64> {
    number_in(value, name).map(|nanos| nanos / t3dd_base::NS_PER_MS as f64)
}

/// A time for a chart: its f32, exact to far below a pixel.
fn shown(millis: Option<f64>) -> Option<f32> {
    millis.map(|millis| millis as f32)
}

/// Writes ` · name time` into `out`.
fn say_time(out: &mut String, name: &str, millis: Option<f32>, language: Language) {
    if !out.is_empty() {
        out.push_str(" · ");
    }
    if !name.is_empty() {
        out.push_str(name);
        out.push(' ');
    }
    write_time(out, millis, language);
}

/// Writes a time, or « -- ».
pub(crate) fn write_time(out: &mut String, millis: Option<f32>, language: Language) {
    match millis {
        Some(millis) => write_number(out, Unit::Millis, f64::from(millis), language),
        None => out.push_str(NO_VALUE),
    }
}

/// Writes `number` as `unit` says, with the words of `language`.
fn write_number(out: &mut String, unit: Unit, number: f64, language: Language) {
    let decimals = if unit == Unit::Millis {
        TIME_DECIMALS
    } else {
        0
    };
    write_measure(out, unit, number, (decimals, language));
}

/// Writes `number` as `unit` says, with `decimals` decimals (a size has its own) and the words of
/// `language`.
fn write_measure(
    out: &mut String,
    unit: Unit,
    number: f64,
    (decimals, language): (usize, Language),
) {
    let after = match unit {
        Unit::ImagesPerSecond => Label::PerSecond.text(language),
        Unit::Hertz => "Hz",
        Unit::Millis => "ms",
        Unit::Bytes => {
            // A size within the memory of a machine, never negative: within a u64.
            let _ = write_size(out, size_shown(number.max(0.0) as u64), language);
            return;
        }
        Unit::Count => {
            write_count(out, number);
            return;
        }
        Unit::Words => "",
    };
    let _ = widgets::write_number(out, number, decimals, labels::decimal_sign());
    if !after.is_empty() {
        out.push('\u{a0}');
        out.push_str(after);
    }
}

/// Fixed (format): the decimals of a time: a tenth of a millisecond is what an eye follows, a
/// hundredth tells a short step from nothing.
const TIME_DECIMALS: usize = 2;

/// Fixed (format): the digits of a group of a count.
const GROUP_DIGITS: usize = 3;

/// Writes a count, its digits by groups of three, a thin space that does not break between two.
fn write_count(out: &mut String, number: f64) {
    let start = out.len();
    let _ = write!(out, "{number:.0}");
    let mut at = out.len();
    while at > start + GROUP_DIGITS {
        at -= GROUP_DIGITS;
        out.insert(at, '\u{202f}');
    }
}

#[cfg(test)]
mod tests;
