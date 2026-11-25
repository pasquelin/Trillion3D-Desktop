//! What the conductor reads of the settings of the domain `frame` (`docs/design/frame.md`
//! §9), at their defaults until frame-L6 declares them and feeds their values.

use t3dd_base::{NameKey, Rate};

use crate::clock::{
    CatchupLimits, ClockMode, ClockSettings, SimSpeed, VariableBounds, lockstep_substeps,
    ticks_per_job_for_span,
};

/// The bounds of `frame.wait.helper_slice_ms` (§9, amendment 9 point 15), until frame-L6
/// declares them.
const HELPER_SLICE_MS: (u32, u32) = (1, 1_000);

/// Nanoseconds in a millisecond: a unit, for the settings counted in milliseconds.
const NS_PER_MS: u64 = 1_000_000;

/// How the conductor is driven (§3.17 point 9).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ConductorDrive {
    /// It owns its loop and its wait: `FrameConductor::run`.
    Owned,
    /// A host calls it once per image with its own time (a page of the browser, the loop of
    /// the web engine): `FrameConductor::run_one_image`, which never waits.
    Host,
}

/// The name of the main output stage: `frame.output.phase_master` names it by default.
pub const MAIN_OUTPUT: NameKey = match NameKey::new("main") {
    Ok(key) => key,
    Err(_) => panic!("`main` is a name key"),
};

/// The values the conductor reads, each that of a setting of §9 at its default.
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
    /// `frame.time_scale`.
    pub time_scale: SimSpeed,
    /// `frame.sim.catchup_span_ms`.
    pub catchup_span_ms: u32,
    /// `frame.sim.max_ticks_per_job`; `None`: `auto`.
    pub max_ticks_per_job: Option<u32>,
    /// `frame.sim.max_backlog_ticks`; `None`: `auto`.
    pub max_backlog_ticks: Option<u32>,
    /// `frame.pipeline.max_pending_ticks`; `None`: `auto`.
    pub max_pending_ticks: Option<u32>,
    /// `frame.sim.variable.min_step_fraction`.
    pub min_step_fraction: u32,
    /// `frame.sim.variable.max_step_ticks`; `None`: `auto`.
    pub max_step_ticks: Option<u32>,
    /// `frame.lockstep.substeps`; `None`: `auto`.
    pub lockstep_substeps: Option<u32>,
    /// `frame.settings.mailbox_slots` (amendment 7, point 12).
    pub settings_mailbox_slots: usize,
    /// `frame.clock.external_timeout_periods`.
    pub external_timeout_periods: u32,
    /// `frame.output.phase_master`.
    pub phase_master: NameKey,
    /// `frame.pacing.markers`.
    pub pacing_markers: bool,
    /// The wakes over which the precision of the wait is measured: a setting the design
    /// does not declare yet (frame-L2's report), at the value given here.
    pub wait_precision_window: usize,
    /// `frame.wait.helper_slice_ms` (amendment 9, point 15): under Windows and Xbox, the
    /// longest sleep of a helper of the wait, the stop read between two; 1 to 1 000.
    pub wait_helper_slice_ms: u32,
}

impl Default for FrameSettings {
    fn default() -> Self {
        Self {
            tracks_initial: 4,
            tracks_limit: 256,
            pipeline_slots: 3,
            clock_mode: ClockMode::Realtime,
            time_scale: SimSpeed::NORMAL,
            catchup_span_ms: 67,
            max_ticks_per_job: None,
            max_backlog_ticks: None,
            max_pending_ticks: None,
            min_step_fraction: 64,
            max_step_ticks: None,
            lockstep_substeps: None,
            settings_mailbox_slots: 8,
            external_timeout_periods: 4,
            phase_master: MAIN_OUTPUT,
            pacing_markers: true,
            wait_precision_window: 1_024,
            wait_helper_slice_ms: 50,
        }
    }
}

impl FrameSettings {
    /// The longest sleep of a helper of the wait, from `frame.wait.helper_slice_ms`.
    pub fn helper_slice(&self) -> t3dd_base::NanoDuration {
        t3dd_base::NanoDuration(
            u64::from(
                self.wait_helper_slice_ms
                    .clamp(HELPER_SLICE_MS.0, HELPER_SLICE_MS.1),
            ) * NS_PER_MS,
        )
    }

    /// The bounds of catching up of a track at `rate`: the values set, or their `auto`
    /// rules (§3.6, §9).
    pub fn catchup_limits(&self, rate: Rate) -> CatchupLimits {
        let job = self
            .max_ticks_per_job
            .unwrap_or_else(|| ticks_per_job_for_span(rate, self.catchup_span_ms))
            .max(1);
        let mut limits = CatchupLimits::derived(job);
        if let Some(backlog) = self.max_backlog_ticks {
            limits.max_backlog_ticks = backlog.max(1);
            limits.max_pending_ticks = backlog.max(1);
        }
        if let Some(pending) = self.max_pending_ticks {
            limits.max_pending_ticks = pending.max(1);
        }
        limits
    }

    /// In lockstep, `max_pending_ticks` of a track at `rate` raised to its steps per image:
    /// the value asked and the value taken, when it is raised; what the journal says when the
    /// track is added (`frame.md` amendment 8, point 9).
    pub fn lockstep_raise(&self, rate: Rate, output: Option<Rate>) -> Option<(u32, u32)> {
        self.raise(
            self.catchup_limits(rate).max_pending_ticks,
            self.substeps(rate, output),
        )
    }

    /// The steps per image in lockstep: the value set, or its `auto` rule from `output`.
    pub(crate) fn substeps(&self, rate: Rate, output: Option<Rate>) -> u32 {
        self.lockstep_substeps
            .unwrap_or_else(|| output.map_or(1, |output| lockstep_substeps(rate, output)))
            .max(1)
    }

    /// In lockstep, `asked` raised to `substeps` when it is lower.
    fn raise(&self, asked: u32, substeps: u32) -> Option<(u32, u32)> {
        (self.clock_mode == ClockMode::Lockstep && asked < substeps).then_some((asked, substeps))
    }

    /// What the clock of a track at `rate` reads, with `output`, the rate of the phase
    /// master, for the `auto` rule of the steps per image in lockstep.
    /// In lockstep, the steps of an image are published together: `max_pending_ticks` is
    /// raised to the steps per image when it is lower (`frame.md` amendment 4, point 6).
    pub fn clock_settings(&self, rate: Rate, output: Option<Rate>) -> ClockSettings {
        let mut limits = self.catchup_limits(rate);
        let substeps = self.substeps(rate, output);
        if let Some((_, raised)) = self.raise(limits.max_pending_ticks, substeps) {
            limits.max_pending_ticks = raised;
        }
        ClockSettings {
            mode: self.clock_mode,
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
