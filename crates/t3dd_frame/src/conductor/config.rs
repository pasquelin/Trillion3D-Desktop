//! What the conductor reads of the settings of the domain `frame` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md`
//! §9): plain values, read from the declarations of
//! `crate::settings` by `FrameSettings::read`, and checked against their declared bounds
//! when a conductor is made, so that a conductor made without a registry refuses a value out
//! of its range and never brings it back in silence.

use core::num::NonZeroU32;
use core::ops::RangeInclusive;

use t3dd_base::{BuiltDetail, EngineError, ErrorCode, MessageTemplate, NS_PER_MS, NameKey, Rate};
use t3dd_settings::SettingRef;

use crate::clock::{
    CatchupLimits, ClockMode, ClockSettings, SimSpeed, StepMode, VariableBounds, lockstep_substeps,
    ticks_per_job_for_span,
};
use crate::settings::{
    FrameClockSourceSettings, FrameConductorSettings, FrameLockstepSettings, FrameMailboxSettings,
    FrameOutputSettings, FramePipelineSettings, FrameSimSettings, FrameTimeSettings,
    FrameTracksSettings, FrameVariableStepSettings, FrameWaitSettings,
};
use crate::track::FrameError;

/// How the conductor is driven (§3.17).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ConductorDrive {
    /// It owns its loop and its wait: `FrameConductor::run`.
    Owned,
    /// A host calls it once per image with its own time (a page of the browser, the loop of
    /// the web engine): `FrameConductor::run_one_image`, which never waits.
    Host,
}

/// Fixed (format): the name of the main output stage, the one an output address names when it
/// names no other: the default of `frame.output.phase_master` and the stage it falls back to.
/// Not a setting: it is the name of a stage, as a module's name is; which stage leads is the
/// setting.
pub const MAIN_OUTPUT: NameKey = match NameKey::new("main") {
    Ok(key) => key,
    Err(_) => panic!("`main` is a name key"),
};

/// The speed of `scale`, a declared value of `frame.time_scale`, at compile time: a value
/// outside the speeds a `SimSpeed` holds stops the compilation.
const fn declared_speed(scale: f64) -> SimSpeed {
    match SimSpeed::new(scale) {
        Some(speed) => speed,
        None => panic!(
            "{}",
            t3dd_base::joined_text!(
                "a declared value of ",
                FrameTimeSettings::TIME_SCALE_NAME,
                " is a speed"
            )
        ),
    }
}

/// The speed of the declared default of `frame.time_scale`.
const DEFAULT_TIME_SCALE: SimSpeed = declared_speed(FrameTimeSettings::TIME_SCALE_DEFAULT);

/// The speeds of the declared bounds of `frame.time_scale`, converted as a value is: a speed
/// is compared to them, so that a bound is never refused for the rounding of its conversion.
const TIME_SCALE_SPEEDS: (SimSpeed, SimSpeed) = (
    declared_speed(*FrameTimeSettings::TIME_SCALE_RANGE.start()),
    declared_speed(*FrameTimeSettings::TIME_SCALE_RANGE.end()),
);

/// The declared default of `frame.sim.variable.min_step_fraction`, a divisor: a default of
/// zero stops the compilation.
const DEFAULT_MIN_STEP_FRACTION: NonZeroU32 =
    match NonZeroU32::new(FrameVariableStepSettings::MIN_STEP_FRACTION_DEFAULT) {
        Some(fraction) => fraction,
        None => panic!(
            "{}",
            t3dd_base::joined_text!(
                "the default of ",
                FrameVariableStepSettings::MIN_STEP_FRACTION_NAME,
                " is not zero"
            )
        ),
    };

/// The values the conductor reads, each that of a setting of §9.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FrameSettings {
    /// `frame.tracks.initial`: the room of the table of tracks at start.
    pub tracks_initial: usize,
    /// `frame.tracks.limit`: the most tracks; the port of end holds as many lots, plus one per
    /// stage.
    pub tracks_limit: usize,
    /// `frame.pipeline.slots`: the slots of the ring of each track.
    pub pipeline_slots: usize,
    /// `frame.clock_mode`.
    pub clock_mode: ClockMode,
    /// The nine settings of the clock of scope `track` the conductor holds: those every track
    /// reads where its world holds no copy of them.
    pub track_clock: TrackClockSettings,
    /// `frame.settings.mailbox_slots`.
    pub settings_mailbox_slots: usize,
    /// `frame.clock.external_timeout_periods`.
    pub external_timeout_periods: u32,
    /// `frame.output.phase_master`: the name key of the master stage; one that no living
    /// stage has gives the main stage, or the first stage when there is no main one.
    pub phase_master: NameKey,
    /// `frame.output.hidden_after_ms`: how long a stage that may skip goes without being shown
    /// (an image launched, or a rest for want of news), beside `hidden_after_periods` of its own
    /// periods, before it counts as hidden.
    pub hidden_after_ms: u32,
    /// `frame.output.hidden_after_periods`: the periods of its own, at least two, a stage that
    /// may skip goes without being shown, beside `hidden_after_ms`, before it counts as hidden.
    pub hidden_after_periods: u32,
    /// `frame.output.names_limit`: the new names of stages put in the table of names at most.
    pub output_names_limit: u32,
    /// `frame.output.graph_retry_ms`: how long after a graph of a stage put off its exchange is
    /// tried again at the latest.
    pub output_graph_retry_ms: u32,
    /// `frame.pacing.markers`.
    pub pacing_markers: bool,
    /// `frame.wait.precision_window`: the wakes over which the
    /// precision of the wait is measured, the window a host gives the waiter it builds.
    pub wait_precision_window: usize,
    /// `frame.wait.helper_slice_ms`: under Windows and Xbox, the
    /// longest sleep of a helper of the wait, the stop read between two.
    pub wait_helper_slice_ms: u32,
    /// `frame.wait.play_slice_us`: without a worker of a family, the longest the conductor plays
    /// in one go before it looks again at its port and at the stop.
    pub wait_play_slice_us: u32,
    /// `frame.wait.timer_slack_ns`: the timer slack posed on the conductor's thread; 0 keeps
    /// the slack of the system.
    pub wait_timer_slack_ns: u32,
}

impl Default for FrameSettings {
    /// The declared defaults of every setting the conductor reads.
    fn default() -> Self {
        Self::convert(
            &FrameConductorSettings::default(),
            DEFAULT_TIME_SCALE,
            DEFAULT_MIN_STEP_FRACTION,
        )
    }
}

/// A count of the declarations, which hold it in a narrower width, for the conductor, which
/// counts in `usize`: never narrower than 16 bits.
#[inline]
fn count(value: u16) -> usize {
    usize::from(value)
}

/// A count of 32 bits for the conductor; a target whose `usize` holds less is not one the
/// engine runs on, and the value is checked against its bounds after.
#[inline]
fn wide_count(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// The name of `setting`, for a message.
fn name_of(setting: SettingRef) -> &'static str {
    setting.decl().map_or("", |decl| decl.name)
}

/// The template of a value outside the bounds of its setting: its text is made when the
/// conductor is made, off the frame, so that a long name is never cut.
static OUT_OF_BOUNDS: MessageTemplate = MessageTemplate::checked(
    "{setting} is {value}, outside its bounds {least} to {most}",
    &["setting", "value", "least", "most"],
    Some("give a value within its bounds"),
    Some(t3dd_settings::commands::commands::DescribeCommand::NAME),
);

/// A value of a setting, as a message carries it.
pub(crate) trait AsDetail: Copy + PartialOrd {
    /// The detail of the value.
    fn detail(self) -> BuiltDetail;
}

impl AsDetail for u32 {
    fn detail(self) -> BuiltDetail {
        BuiltDetail::Unsigned(u64::from(self))
    }
}

impl AsDetail for u64 {
    fn detail(self) -> BuiltDetail {
        BuiltDetail::Unsigned(self)
    }
}

impl AsDetail for f64 {
    fn detail(self) -> BuiltDetail {
        BuiltDetail::Float(self)
    }
}

/// A count of the conductor, in `usize`, as a bound or a refusal counts it.
pub(crate) fn wide(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

/// `range`, declared in a narrower width, as a count of the conductor is judged against it.
fn widened<T: Copy + Into<u64>>(range: &RangeInclusive<T>) -> RangeInclusive<u64> {
    (*range.start()).into()..=(*range.end()).into()
}

/// The refusal of the count `value` of `setting`, outside `range`, declared in a narrower
/// width, which it cites.
pub(crate) fn count_out_of_range<T: Copy + Into<u64>>(
    setting: SettingRef,
    value: usize,
    range: &RangeInclusive<T>,
) -> FrameError {
    out_of_range(setting, wide(value), &widened(range))
}

/// The refusal of `value` of `setting`, outside `range`, which it cites.
fn out_of_range<T: AsDetail>(
    setting: SettingRef,
    value: T,
    range: &RangeInclusive<T>,
) -> FrameError {
    let details = vec![
        ("setting", BuiltDetail::Text(String::from(name_of(setting)))),
        ("value", value.detail()),
        ("least", range.start().detail()),
        ("most", range.end().detail()),
    ];
    built(t3dd_settings::codes::OUT_OF_RANGE, &OUT_OF_BOUNDS, details)
}

/// Whether a room at start of `room` tracks fits the most tracks, `most`: the one judgement
/// of this combination, for the conductor's check and for the check of the set
/// `frame.tracks` in the registry.
pub(crate) const fn room_within_limit(room: u64, most: u64) -> bool {
    room <= most
}

/// The template of a room at start above the most tracks.
static INITIAL_ABOVE_LIMIT: MessageTemplate = MessageTemplate::checked(
    "{initial} is {room}, above {limit}, which is {most}",
    &["initial", "room", "limit", "most"],
    Some("give a room at start within the most tracks"),
    Some(t3dd_settings::commands::commands::DescribeCommand::NAME),
);

/// The refusal of a room at start, `room` tracks, above the most tracks, `most`.
fn initial_above_limit(room: usize, most: usize) -> FrameError {
    let tracks = |value: usize| BuiltDetail::Unsigned(wide(value));
    let details = vec![
        (
            "initial",
            BuiltDetail::Text(String::from(name_of(FrameTracksSettings::INITIAL))),
        ),
        ("room", tracks(room)),
        (
            "limit",
            BuiltDetail::Text(String::from(name_of(FrameTracksSettings::LIMIT))),
        ),
        ("most", tracks(most)),
    ];
    built(
        t3dd_settings::codes::INVALID_COMBINATION,
        &INITIAL_ABOVE_LIMIT,
        details,
    )
}

/// The error `code`, its text made once from `template` and `details`: each mark `{name}`
/// of the text replaced by the detail of that name. Off the frame only.
fn built(
    code: ErrorCode,
    template: &'static MessageTemplate,
    details: Vec<(&'static str, BuiltDetail)>,
) -> FrameError {
    let mut text = String::from(template.text);
    for (name, detail) in &details {
        text = text.replace(&format!("{{{name}}}"), &detail.to_string());
    }
    EngineError::built(code, template, text, details)
}

/// `value` of `setting` within `range`, or the refusal that cites the range: the one check of
/// a bound of the crate, the conductor's and that of the wait it is given.
pub(crate) fn within<T: AsDetail>(
    setting: SettingRef,
    value: T,
    range: &RangeInclusive<T>,
) -> Result<(), FrameError> {
    if range.contains(&value) {
        Ok(())
    } else {
        Err(out_of_range(setting, value, range))
    }
}

/// The slice of the play (`frame.wait.play_slice_us`) and the timer slack
/// (`frame.wait.timer_slack_ns`) within their bounds: when a conductor is made, and at each change
/// in play.
pub(super) fn check_play(slice_us: u32, slack_ns: u32) -> Result<(), FrameError> {
    within(
        FrameWaitSettings::PLAY_SLICE_US,
        slice_us,
        &FrameWaitSettings::PLAY_SLICE_US_RANGE,
    )?;
    within(
        FrameWaitSettings::TIMER_SLACK_NS,
        slack_ns,
        &FrameWaitSettings::TIMER_SLACK_NS_RANGE,
    )
}

/// A count of the conductor of `setting` within `range`, declared in a narrower width.
fn count_within<T: Copy + Into<u64>>(
    setting: SettingRef,
    value: usize,
    range: &RangeInclusive<T>,
) -> Result<(), FrameError> {
    within(setting, wide(value), &widened(range))
}

/// An optional value of `setting`, empty or within `range`.
fn optional_within(
    setting: SettingRef,
    value: Option<u32>,
    range: &RangeInclusive<u32>,
) -> Result<(), FrameError> {
    value.map_or(Ok(()), |value| within(setting, value, range))
}

impl FrameSettings {
    /// The values of `sets`, the settings the host resolved, checked against their bounds.
    ///
    /// # Errors
    ///
    /// `setting.out_of_range`, naming the setting and its bounds: a value its registry would
    /// have refused; `setting.invalid_combination`, naming both settings, when
    /// `frame.tracks.initial` is above `frame.tracks.limit`.
    pub fn read(sets: &FrameConductorSettings) -> Result<Self, FrameError> {
        // The values converted are checked as written, before their conversion: every value
        // within the bounds converts.
        let scale = sets.time.time_scale;
        let scales = FrameTimeSettings::TIME_SCALE_RANGE;
        within(FrameTimeSettings::TIME_SCALE, scale, &scales)?;
        let speed = SimSpeed::new(scale)
            .ok_or_else(|| out_of_range(FrameTimeSettings::TIME_SCALE, scale, &scales))?;
        let fraction = sets.variable.min_step_fraction;
        let fractions = FrameVariableStepSettings::MIN_STEP_FRACTION_RANGE;
        within(
            FrameVariableStepSettings::MIN_STEP_FRACTION,
            fraction,
            &fractions,
        )?;
        let fraction = NonZeroU32::new(fraction).ok_or_else(|| {
            out_of_range(
                FrameVariableStepSettings::MIN_STEP_FRACTION,
                fraction,
                &fractions,
            )
        })?;
        // The converted values are checked above, as written: `check_converted` is not run
        // again here (the conductor's `check` runs it, for every `FrameSettings` it is given).
        let read = Self::convert(sets, speed, fraction);
        read.check_plain()?;
        Ok(read)
    }

    /// The values of `sets`, the time scale at `speed` and the divisor of a variable step
    /// `fraction`, converted already.
    fn convert(sets: &FrameConductorSettings, speed: SimSpeed, fraction: NonZeroU32) -> Self {
        Self {
            tracks_initial: count(sets.tracks.initial),
            tracks_limit: count(sets.tracks.limit),
            pipeline_slots: count(sets.pipeline.slots),
            clock_mode: sets.time.clock_mode,
            track_clock: TrackClockSettings {
                time_scale: speed,
                catchup_span_ms: sets.sim.catchup_span_ms,
                max_ticks_per_job: sets.sim.max_ticks_per_job,
                max_backlog_ticks: sets.sim.max_backlog_ticks,
                backlog_lots: sets.sim.backlog_lots,
                max_pending_ticks: sets.pipeline.max_pending_ticks,
                min_step_fraction: fraction,
                max_step_ticks: sets.variable.max_step_ticks,
                lockstep_substeps: sets.lockstep.substeps,
                rate_hz: None,
                step_mode: None,
            },
            settings_mailbox_slots: count(sets.mailbox.mailbox_slots),
            external_timeout_periods: sets.clock_source.external_timeout_periods,
            phase_master: sets.output.phase_master,
            hidden_after_ms: sets.output.hidden_after_ms,
            hidden_after_periods: sets.output.hidden_after_periods,
            output_names_limit: sets.output.names_limit,
            output_graph_retry_ms: sets.output.graph_retry_ms,
            pacing_markers: sets.pacing.markers,
            wait_precision_window: wide_count(sets.wait.precision_window),
            wait_helper_slice_ms: sets.wait.helper_slice_ms,
            wait_play_slice_us: sets.wait.play_slice_us,
            wait_timer_slack_ns: sets.wait.timer_slack_ns,
        }
    }

    /// Whether every value is within the bounds its setting declares: what a conductor made
    /// without a registry checks first.
    ///
    /// # Errors
    ///
    /// `setting.out_of_range`, naming the first setting out of its bounds and the bounds;
    /// `setting.invalid_combination`, naming both settings, when `frame.tracks.initial` is
    /// above `frame.tracks.limit`.
    pub fn check(&self) -> Result<(), FrameError> {
        self.check_converted()?;
        self.check_plain()
    }

    /// The values converted from what was written, the time scale and the divisor of a
    /// variable step, against their bounds: what `read` checks before their conversion.
    fn check_converted(&self) -> Result<(), FrameError> {
        // A speed against the speeds of the bounds: exact, as a value of `SimSpeed` is.
        let (slowest, fastest) = TIME_SCALE_SPEEDS;
        let scale = self.track_clock.time_scale.as_f64();
        if !(slowest.as_f64()..=fastest.as_f64()).contains(&scale) {
            return Err(out_of_range(
                FrameTimeSettings::TIME_SCALE,
                scale,
                &FrameTimeSettings::TIME_SCALE_RANGE,
            ));
        }
        within(
            FrameVariableStepSettings::MIN_STEP_FRACTION,
            self.track_clock.min_step_fraction.get(),
            &FrameVariableStepSettings::MIN_STEP_FRACTION_RANGE,
        )
    }

    /// Every value taken as written against its bounds, and the room at start against the
    /// most tracks.
    fn check_plain(&self) -> Result<(), FrameError> {
        count_within(
            FrameTracksSettings::INITIAL,
            self.tracks_initial,
            &FrameTracksSettings::INITIAL_RANGE,
        )?;
        count_within(
            FrameTracksSettings::LIMIT,
            self.tracks_limit,
            &FrameTracksSettings::LIMIT_RANGE,
        )?;
        count_within(
            FramePipelineSettings::SLOTS,
            self.pipeline_slots,
            &FramePipelineSettings::SLOTS_RANGE,
        )?;
        within(
            FrameSimSettings::CATCHUP_SPAN_MS,
            self.track_clock.catchup_span_ms,
            &FrameSimSettings::CATCHUP_SPAN_MS_RANGE,
        )?;
        optional_within(
            FrameSimSettings::MAX_TICKS_PER_JOB,
            self.track_clock.max_ticks_per_job,
            &FrameSimSettings::MAX_TICKS_PER_JOB_RANGE,
        )?;
        optional_within(
            FrameSimSettings::MAX_BACKLOG_TICKS,
            self.track_clock.max_backlog_ticks,
            &FrameSimSettings::MAX_BACKLOG_TICKS_RANGE,
        )?;
        within(
            FrameSimSettings::BACKLOG_LOTS,
            self.track_clock.backlog_lots,
            &FrameSimSettings::BACKLOG_LOTS_RANGE,
        )?;
        optional_within(
            FramePipelineSettings::MAX_PENDING_TICKS,
            self.track_clock.max_pending_ticks,
            &FramePipelineSettings::MAX_PENDING_TICKS_RANGE,
        )?;
        optional_within(
            FrameVariableStepSettings::MAX_STEP_TICKS,
            self.track_clock.max_step_ticks,
            &FrameVariableStepSettings::MAX_STEP_TICKS_RANGE,
        )?;
        optional_within(
            FrameLockstepSettings::SUBSTEPS,
            self.track_clock.lockstep_substeps,
            &FrameLockstepSettings::SUBSTEPS_RANGE,
        )?;
        count_within(
            FrameMailboxSettings::MAILBOX_SLOTS,
            self.settings_mailbox_slots,
            &FrameMailboxSettings::MAILBOX_SLOTS_RANGE,
        )?;
        within(
            FrameClockSourceSettings::EXTERNAL_TIMEOUT_PERIODS,
            self.external_timeout_periods,
            &FrameClockSourceSettings::EXTERNAL_TIMEOUT_PERIODS_RANGE,
        )?;
        within(
            FrameOutputSettings::HIDDEN_AFTER_MS,
            self.hidden_after_ms,
            &FrameOutputSettings::HIDDEN_AFTER_MS_RANGE,
        )?;
        within(
            FrameOutputSettings::HIDDEN_AFTER_PERIODS,
            self.hidden_after_periods,
            &FrameOutputSettings::HIDDEN_AFTER_PERIODS_RANGE,
        )?;
        within(
            FrameOutputSettings::NAMES_LIMIT,
            self.output_names_limit,
            &FrameOutputSettings::NAMES_LIMIT_RANGE,
        )?;
        within(
            FrameOutputSettings::GRAPH_RETRY_MS,
            self.output_graph_retry_ms,
            &FrameOutputSettings::GRAPH_RETRY_MS_RANGE,
        )?;
        count_within(
            FrameWaitSettings::PRECISION_WINDOW,
            self.wait_precision_window,
            &FrameWaitSettings::PRECISION_WINDOW_RANGE,
        )?;
        within(
            FrameWaitSettings::HELPER_SLICE_MS,
            self.wait_helper_slice_ms,
            &FrameWaitSettings::HELPER_SLICE_MS_RANGE,
        )?;
        check_play(self.wait_play_slice_us, self.wait_timer_slack_ns)?;
        if !room_within_limit(wide(self.tracks_initial), wide(self.tracks_limit)) {
            return Err(initial_above_limit(self.tracks_initial, self.tracks_limit));
        }
        Ok(())
    }

    /// The longest the conductor plays in one go without a worker of a family, from
    /// `frame.wait.play_slice_us`.
    pub fn play_slice(&self) -> t3dd_base::NanoDuration {
        t3dd_base::NanoDuration(u64::from(self.wait_play_slice_us) * t3dd_base::NS_PER_US)
    }

    /// How long after a graph of a stage put off its exchange is tried again at the latest, from
    /// `frame.output.graph_retry_ms`.
    pub(crate) fn output_graph_retry(&self) -> t3dd_base::NanoDuration {
        t3dd_base::NanoDuration::from_millis(u64::from(self.output_graph_retry_ms))
    }

    /// The longest sleep of a helper of the wait, from `frame.wait.helper_slice_ms`.
    pub fn helper_slice(&self) -> t3dd_base::NanoDuration {
        t3dd_base::NanoDuration(u64::from(self.wait_helper_slice_ms) * NS_PER_MS)
    }
}

/// The nine settings of the clock of one track, of scope `track`: read
/// in the copies of its world when a version changes one of their five sets, the values every
/// track reads (`FrameSettings::track_clock`, held there) where its world holds no copy.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TrackClockSettings {
    /// `frame.time_scale`.
    pub time_scale: SimSpeed,
    /// `frame.sim.catchup_span_ms`.
    pub catchup_span_ms: u32,
    /// `frame.sim.max_ticks_per_job`; `None`: `auto`.
    pub max_ticks_per_job: Option<u32>,
    /// `frame.sim.max_backlog_ticks`; `None`: `auto`.
    pub max_backlog_ticks: Option<u32>,
    /// `frame.sim.backlog_lots`.
    pub backlog_lots: u32,
    /// `frame.pipeline.max_pending_ticks`; `None`: `auto`.
    pub max_pending_ticks: Option<u32>,
    /// `frame.sim.variable.min_step_fraction`, a divisor: never zero.
    pub min_step_fraction: NonZeroU32,
    /// `frame.sim.variable.max_step_ticks`; `None`: `auto`.
    pub max_step_ticks: Option<u32>,
    /// `frame.lockstep.substeps`; `None`: `auto`.
    pub lockstep_substeps: Option<u32>,
    /// `frame.sim.rate_hz` as the copies of the track's world say it; `None`: the rate the
    /// track was added with, which no copy changed.
    pub rate_hz: Option<Rate>,
    /// `frame.sim.step_mode` as the copies of the track's world say it; `None`: the mode the
    /// track was added with.
    pub step_mode: Option<StepMode>,
}

impl TrackClockSettings {
    /// The bounds of catching up of a track at `rate`: the values set, or their `auto`
    /// rules (§3.6, §9).
    pub fn catchup_limits(&self, rate: Rate) -> CatchupLimits {
        let job = self
            .max_ticks_per_job
            .unwrap_or_else(|| ticks_per_job_for_span(rate, self.catchup_span_ms));
        let mut limits = CatchupLimits::derived(job, self.backlog_lots);
        if let Some(backlog) = self.max_backlog_ticks {
            limits.max_backlog_ticks = backlog;
            limits.max_pending_ticks = backlog;
        }
        if let Some(pending) = self.max_pending_ticks {
            limits.max_pending_ticks = pending;
        }
        limits
    }

    /// In lockstep (`mode`), `max_pending_ticks` of a track at `rate` raised to its steps per
    /// image: the value asked and the value taken, when it is raised.
    pub fn lockstep_raise(
        &self,
        mode: ClockMode,
        rate: Rate,
        output: Option<Rate>,
    ) -> Option<(u32, u32)> {
        raise(
            mode,
            self.catchup_limits(rate).max_pending_ticks,
            self.substeps(rate, output),
        )
    }

    /// The steps per image in lockstep: the value set, or its `auto` rule from `output`;
    /// without a master stage, one step per image.
    pub(crate) fn substeps(&self, rate: Rate, output: Option<Rate>) -> u32 {
        self.lockstep_substeps
            .unwrap_or_else(|| output.map_or(1, |output| lockstep_substeps(rate, output)))
    }

    /// What the clock of a track at `rate` in the mode `mode` reads, with `output`, the rate of
    /// the phase master, for the `auto` rule of the steps per image in lockstep. In lockstep,
    /// the steps of an image are published together: `max_pending_ticks` is raised to the steps
    /// per image when it is lower.
    pub fn clock_settings(
        &self,
        mode: ClockMode,
        rate: Rate,
        output: Option<Rate>,
    ) -> ClockSettings {
        let mut limits = self.catchup_limits(rate);
        let substeps = self.substeps(rate, output);
        if let Some((_, raised)) = raise(mode, limits.max_pending_ticks, substeps) {
            limits.max_pending_ticks = raised;
        }
        ClockSettings {
            mode,
            speed: self.time_scale,
            limits,
            variable: VariableBounds {
                min_step_fraction: self.min_step_fraction,
                max_step_ticks: self.max_step_ticks.unwrap_or(limits.max_ticks_per_job),
            },
            lockstep_substeps: substeps,
        }
    }
}

/// In lockstep (`mode`), `asked` raised to `substeps` when it is lower.
fn raise(mode: ClockMode, asked: u32, substeps: u32) -> Option<(u32, u32)> {
    (mode == ClockMode::Lockstep && asked < substeps).then_some((asked, substeps))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::FrameOutputSettings;

    /// The conductor's defaults are the declared ones, read through the one reader.
    #[test]
    fn defaults_are_the_declared_ones() {
        let declared = FrameConductorSettings::default();
        let Ok(read) = FrameSettings::read(&declared) else {
            panic!("the declared defaults are within their bounds");
        };
        assert_eq!(read, FrameSettings::default());
        assert_eq!(
            read.tracks_initial,
            usize::from(FrameTracksSettings::INITIAL_DEFAULT)
        );
        assert_eq!(
            read.track_clock.backlog_lots,
            FrameSimSettings::BACKLOG_LOTS_DEFAULT
        );
        assert_eq!(read.track_clock.time_scale, SimSpeed::NORMAL);
        assert_eq!(read.phase_master, MAIN_OUTPUT);
        assert_eq!(read.track_clock.max_ticks_per_job, None);
        assert!(read.check().is_ok());
    }

    /// A value the registry would refuse is refused by the reader, with its bounds.
    #[test]
    fn reader_refuses_a_value_out_of_its_bounds() {
        let mut sets = FrameConductorSettings::default();
        sets.time.time_scale = *FrameTimeSettings::TIME_SCALE_RANGE.end() * 2.0;
        let Err(error) = FrameSettings::read(&sets) else {
            panic!("a time scale past its bounds is refused");
        };
        assert_eq!(error.code, t3dd_settings::codes::OUT_OF_RANGE);
        assert!(
            error
                .to_string()
                .contains(FrameTimeSettings::TIME_SCALE_NAME)
        );
        let mut sets = FrameConductorSettings::default();
        sets.sim.max_ticks_per_job = Some(*FrameSimSettings::MAX_TICKS_PER_JOB_RANGE.end() + 1);
        assert!(FrameSettings::read(&sets).is_err());
    }

    /// `frame.sim.backlog_lots` sets the lag a track tolerates: three lots of the steps of a
    /// lot, where the default gives its own count of lots.
    #[test]
    fn backlog_lots_sets_the_lag_tolerated() {
        let settings = FrameSettings {
            track_clock: TrackClockSettings {
                backlog_lots: 3,
                ..FrameSettings::default().track_clock
            },
            ..FrameSettings::default()
        };
        let limits = settings.track_clock.catchup_limits(Rate::whole(120));
        let job =
            ticks_per_job_for_span(Rate::whole(120), FrameSimSettings::CATCHUP_SPAN_MS_DEFAULT);
        assert_eq!(limits.max_ticks_per_job, job);
        assert_eq!(limits.max_backlog_ticks, 3 * job);
        assert_eq!(limits.max_pending_ticks, 3 * job);
        assert_eq!(
            FrameSettings::default()
                .track_clock
                .catchup_limits(Rate::whole(120))
                .max_backlog_ticks,
            FrameSimSettings::BACKLOG_LOTS_DEFAULT * job
        );
    }

    /// The master stage: the key the setting holds, the main stage by default.
    #[test]
    fn phase_master_is_the_key_read() {
        // The default is the main stage, read from its constant.
        assert_eq!(FrameOutputSettings::PHASE_MASTER_DEFAULT, MAIN_OUTPUT);
        assert_eq!(FrameSettings::default().phase_master, MAIN_OUTPUT);
        let side = t3dd_base::test_support::name_key("side");
        let sets = FrameConductorSettings {
            output: FrameOutputSettings {
                phase_master: side,
                ..FrameOutputSettings::default()
            },
            ..FrameConductorSettings::default()
        };
        let Ok(read) = FrameSettings::read(&sets) else {
            panic!("a named master is read");
        };
        assert_eq!(read.phase_master, side);
    }

    /// The slice of the helpers is the value set, no longer brought back within its bounds:
    /// a value past them is refused by `check`, not shortened.
    #[test]
    fn helper_slice_is_never_brought_back() {
        let most = *FrameWaitSettings::HELPER_SLICE_MS_RANGE.end();
        let settings = FrameSettings {
            wait_helper_slice_ms: most + 1,
            ..FrameSettings::default()
        };
        assert_eq!(settings.helper_slice().0, u64::from(most + 1) * NS_PER_MS);
        assert!(settings.check().is_err());
    }

    /// The highest bound of `range`, or its lowest.
    fn bound_of<T: Copy>(range: &RangeInclusive<T>, highest: bool) -> T {
        if highest {
            *range.end()
        } else {
            *range.start()
        }
    }

    /// Each setting converted for the conductor is read at both of its bounds: a bound is
    /// checked as written, before its conversion, and the lowest time scale used to be refused
    /// once rounded to a speed.
    #[test]
    fn converted_settings_hold_at_both_bounds() {
        let read = |sets: &FrameConductorSettings, what: &str| {
            if let Err(error) = FrameSettings::read(sets) {
                panic!("{what}: {error}");
            }
        };
        for highest in [false, true] {
            let mut sets = FrameConductorSettings::default();
            sets.time.time_scale = bound_of(&FrameTimeSettings::TIME_SCALE_RANGE, highest);
            read(&sets, FrameTimeSettings::TIME_SCALE_NAME);
            let mut sets = FrameConductorSettings::default();
            sets.variable.min_step_fraction =
                bound_of(&FrameVariableStepSettings::MIN_STEP_FRACTION_RANGE, highest);
            read(&sets, FrameVariableStepSettings::MIN_STEP_FRACTION_NAME);
            let mut sets = FrameConductorSettings::default();
            sets.wait.precision_window =
                bound_of(&FrameWaitSettings::PRECISION_WINDOW_RANGE, highest);
            read(&sets, FrameWaitSettings::PRECISION_WINDOW_NAME);
            let mut sets = FrameConductorSettings::default();
            sets.tracks.initial = bound_of(&FrameTracksSettings::INITIAL_RANGE, highest);
            sets.tracks.limit = bound_of(&FrameTracksSettings::LIMIT_RANGE, highest);
            sets.pipeline.slots = bound_of(&FramePipelineSettings::SLOTS_RANGE, highest);
            sets.mailbox.mailbox_slots =
                bound_of(&FrameMailboxSettings::MAILBOX_SLOTS_RANGE, highest);
            read(&sets, "the counts");
        }
    }
}
