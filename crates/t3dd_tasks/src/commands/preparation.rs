//! What `task.preparation.status` answers (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 8):
//! the window of preparation, its kind and since when; the tracks that play; the width, `H` and
//! `M`; the estimate of memory and its source; the mode of play, the priority taken in play and
//! what is blocked; the state of the guard; the helpers born, allowed and busy, per set; the steps
//! taken by them and by the others.

use crate::participant::Scheduler;
use crate::preparation::{HelperSet, reading};

/// A set of helpers, as `task.preparation.status` gives it.
#[t3dd_command::command_result]
#[reflect(name = "task.preparation_set", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PreparationSetEntry {
    /// `loading_screen` or `in_play`.
    #[reflect(trusted)]
    pub set: String,
    /// The helpers born and not left.
    pub alive: u64,
    /// The helpers allowed to take a step now (`H` of the set).
    pub allowed: u64,
    /// The helpers that run a step now.
    pub busy: u64,
}

/// What `task.preparation.status` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.preparation_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PreparationStatus {
    /// Whether a window of preparation is open.
    pub open: bool,
    /// The strictest kind of its openings: `loading_screen` or `in_play`.
    #[reflect(trusted)]
    pub kind: String,
    /// How long it has been open, in milliseconds.
    pub open_ms: u64,
    /// Whether a track plays: a window of the kind `loading_screen` then takes the rule of play.
    pub tracks_playing: bool,
    /// The set whose rule applies: `loading_screen`, `in_play`, or empty while closed.
    #[reflect(trusted)]
    pub rule: String,
    /// `min(s + H, M)`: the creations that may run together.
    pub width: u64,
    /// `H`: the helpers allowed under the rule that applies.
    pub helpers_allowed: u64,
    /// `M`: the creations the bound of memory admits at once; empty for no bound.
    pub memory_admits: Option<u64>,
    /// The creations in flight.
    pub in_flight: u64,
    /// The estimate of one creation, in bytes.
    pub estimate_bytes: u64,
    /// Where it comes from: `default` or `measured`.
    #[reflect(trusted)]
    pub estimate_source: String,
    /// The mode of play: `off`, `free_threads` or `guarded_all`.
    #[reflect(trusted)]
    pub in_play_mode: String,
    /// Where the mode of play comes from: `platform_default`, or `setting` when a source wrote
    /// it.
    #[reflect(trusted)]
    pub in_play_mode_source: String,
    /// The priority the helpers of play took, and what was refused: `sched_idle`,
    /// `sched_idle_refused_nice_19`, `lowest_class`, `normal_policy_lowest`, `class`, `refused`,
    /// or `not_yet`.
    #[reflect(trusted)]
    pub in_play_priority: String,
    /// The threaded group of `cpu.idle` under Linux: `joined`, `not_delegated`, `failed`,
    /// `domain_controllers` (its parent hands domain controllers to its children), or
    /// `not_asked`.
    #[reflect(trusted)]
    pub cgroup_idle: String,
    /// What the guard allows now, before the pressure of memory.
    pub guard_allows: u64,
    /// The level that failed last, while the guard keeps it.
    pub guard_failed_level: Option<u64>,
    /// The last level held without a late stage.
    pub guard_safe_level: u64,
    /// The calm measures since the last climb.
    pub guard_calm: u64,
    /// The stages blamed on the helpers since the start.
    pub guard_blames: u64,
    /// The highest of the trend « helpers off » of the stage of output, in microseconds.
    pub guard_output_trend_us: Option<u64>,
    /// The last report of the stage of output: its time of work, in microseconds.
    pub guard_output_work_us: u64,
    /// The same report: the period of the image, in microseconds.
    pub guard_output_period_us: u64,
    /// The hardware threads permitted to the process (`P`).
    pub hardware_threads: u64,
    /// The two sets.
    pub sets: Vec<PreparationSetEntry>,
    /// The steps of preparation taken by the helpers since the start.
    pub taken_by_helpers: u64,
    /// The steps taken by the workers of service and the attached threads.
    pub taken_by_others: u64,
}

/// Fixed (format): the source of a mode of play no source wrote: the default of the platform.
const MODE_FROM_PLATFORM: &str = "platform_default";
/// Fixed (format): the source of a mode of play a source wrote.
const MODE_FROM_SETTING: &str = "setting";

/// `task.preparation.status`, read off the frame.
pub(crate) fn preparation_of(scheduler: &Scheduler) -> PreparationStatus {
    let read = reading(&scheduler.shared);
    PreparationStatus {
        open: read.open,
        kind: read.kind.name().to_owned(),
        open_ms: read.opened_for.0 / t3dd_base::NS_PER_MS,
        tracks_playing: read.tracks_playing,
        rule: read
            .rule
            .map(HelperSet::name)
            .unwrap_or_default()
            .to_owned(),
        width: u64::from(read.width),
        helpers_allowed: u64::from(read.helpers_allowed),
        memory_admits: (read.admitted_most != u32::MAX).then(|| u64::from(read.admitted_most)),
        in_flight: u64::from(read.in_flight),
        estimate_bytes: read.estimate_bytes,
        estimate_source: read.estimate_source.name().to_owned(),
        in_play_mode: read.in_play_mode.name().to_owned(),
        in_play_mode_source: if read.in_play_mode_written {
            MODE_FROM_SETTING
        } else {
            MODE_FROM_PLATFORM
        }
        .to_owned(),
        in_play_priority: read.in_play_priority.name().to_owned(),
        cgroup_idle: read.cgroup.to_owned(),
        guard_allows: u64::from(read.guard.allows),
        guard_failed_level: read.guard.fail.map(u64::from),
        guard_safe_level: u64::from(read.guard.safe),
        guard_calm: u64::from(read.guard.calm),
        guard_blames: read.guard.blames,
        guard_output_trend_us: read.guard.output_trend_us.map(u64::from),
        guard_output_work_us: u64::from(read.guard.output_last_us.0),
        guard_output_period_us: u64::from(read.guard.output_last_us.1),
        hardware_threads: u64::from(read.hardware_threads),
        sets: HelperSet::ALL
            .iter()
            .zip(read.sets.iter())
            .map(|(set, held)| PreparationSetEntry {
                set: set.name().to_owned(),
                alive: u64::from(held.alive),
                allowed: u64::from(held.allowed),
                busy: u64::from(held.busy),
            })
            .collect(),
        taken_by_helpers: read.taken_by_helpers,
        taken_by_others: read.taken_by_others,
    }
}
