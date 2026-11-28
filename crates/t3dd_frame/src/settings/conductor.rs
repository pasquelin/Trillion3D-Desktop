//! The settings the conductor reads (`docs/design/frame.md` §9, amendments 7 to 9 and 11
//! points 38 to 41 and 49): each default and each bound is written once, here, and
//! `FrameSettings::read` turns them into the plain values of the conductor. The nine settings
//! of the clock of a track take effect as the §9 says (amendment 13 point 98 (b)): three at the
//! next boundary of the track, the others when the loop reloads the ring or the clock of the
//! track, at its next lot of service. A setting whose `auto` rule reads the rate of a track is optional, empty by
//! default: empty is the rule, which the conductor applies track by track with the rate of
//! the track, within the bounds declared here (amendment 11 point 49 (b)). Until a set
//! declares `frame.sim.rate_hz` and makes them derived defaults, the word `auto` is refused
//! for them: their empty value is written `{}` in a file and `null` in JSON.

use t3dd_base::NameKey;
use t3dd_reflect::Reflect;
use t3dd_settings::{CombinationError, SettingRef, SettingSetValue, Settings};

use crate::clock::ClockMode;
use crate::conductor::{MAIN_OUTPUT, room_within_limit};
use crate::ring::MIN_RING_SLOTS;

/// Setting bound (frame.sim.max_ticks_per_job): the most steps one lot plays, and the most
/// nominal steps of a variable step (`frame.sim.variable.max_step_ticks`), whose rule `auto`
/// is `max_ticks_per_job`: one bound for both, so that the rule never gives a value past the
/// bound of the setting it fills. Public in a module the crate does not export: seen by the
/// crate only.
pub const MAX_TICKS_PER_JOB_MOST: u32 = 64;

/// Setting bound (frame.sim.max_backlog_ticks): the most steps due and not begun, and the
/// most steps pending (`frame.pipeline.max_pending_ticks`), whose rule `auto` is
/// `max_backlog_ticks`: one bound for both. Seen by the crate only, as the bound above.
pub const MAX_BACKLOG_TICKS_MOST: u32 = 4096;

/// The settings `frame.*` of the clock of every track.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.time_settings", version = 1, default)]
#[settings(domain = "frame", group = none)]
pub struct FrameTimeSettings {
    /// How the steps of the tracks are due: in real time, as fast as possible, frame by
    /// frame with an output (lockstep), or at the beats of an external source.
    #[setting(default = ClockMode::Realtime, machine = none,
              origin = "reasoning: a host follows real time; a script run without recorded time passes to as_fast_as_possible",
              sources = "session", writer = author,
              takes_effect = reload(host, reason = "the conductor reads it when it is made"))]
    pub clock_mode: ClockMode,

    /// How fast simulated time runs against real time: it spaces the steps out or brings
    /// them closer, never changes their size, so never what the simulation computes.
    #[reflect(range(0.001..=64.0), unit = "none")]
    #[setting(default = 1.0, machine = none,
              origin = "reasoning: normal speed, which changes only the start time of the steps",
              scope = track, sources = "scene, session", writer = author,
              takes_effect = next_boundary)]
    pub time_scale: f64,
}

/// The settings `frame.tracks.*`: the table of the tracks.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.tracks_settings", version = 1, default)]
#[settings(domain = "frame.tracks", group = none, check = tracks_valid)]
pub struct FrameTracksSettings {
    /// The room of the table of tracks at start; it grows then.
    #[reflect(range(1..=64), unit = "count(tracks)")]
    #[setting(default = 4, machine = none,
              origin = "reasoning: a game, a preview, an editor, a test; the table grows then",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "initial capacity"))]
    pub initial: u16,

    /// The most tracks; the port of end holds as many lots, plus one per output stage. At most
    /// as many as there are identifiers of a track.
    #[reflect(range(1..=u16::MAX), unit = "count(tracks)")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: a guard against a creation without end",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the conductor reads it when it is made"))]
    pub limit: u16,
}

/// The full name of `setting`, at compile time.
const fn setting_name(setting: SettingRef) -> &'static str {
    setting.set.settings[setting.field.index()].name
}

/// The settings a room at start above the most tracks puts in cause.
const TRACKS_IN_CAUSE: &[&str] = &[
    setting_name(FrameTracksSettings::INITIAL),
    setting_name(FrameTracksSettings::LIMIT),
];

/// The check of the set `frame.tracks`: the room at start within the most tracks, judged by
/// the one function the conductor's check calls too.
fn tracks_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let room = set.read(FrameTracksSettings::INITIAL.field).as_unsigned();
    let most = set.read(FrameTracksSettings::LIMIT.field).as_unsigned();
    if let (Some(room), Some(most)) = (room, most)
        && !room_within_limit(room, most)
    {
        return Err(CombinationError {
            settings: TRACKS_IN_CAUSE,
            reason: "the room of the table of tracks at start is above the most tracks",
        });
    }
    Ok(())
}

/// The settings `frame.pipeline.*`: the ring of frame slots of each track.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.pipeline_settings", version = 1, default)]
#[settings(domain = "frame.pipeline", group = none)]
pub struct FramePipelineSettings {
    /// The slots of the ring of each track, at least those a ring needs to work.
    #[reflect(range(MIN_RING_SLOTS..=16), unit = "count(slots)")]
    #[setting(default = 3, machine = none,
              origin = "reasoning: one written, one read, one published",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the conductor reads it when it is made"))]
    pub slots: u16,

    /// The most steps published and not yet taken by the output, and the capacity of the
    /// segment index of each slot. Empty (`{}` in a file, `null` in JSON): the rule `auto`,
    /// `max_backlog_ticks` of the track.
    #[reflect(range(1..=MAX_BACKLOG_TICKS_MOST), unit = "ticks")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule auto, back-pressure and dropping together",
              scope = track, sources = "project", writer = author,
              takes_effect = reload(resource("frame_slots"), reason = "the ring of the track and its bounds of catching up are taken at its next lot of service"))]
    pub max_pending_ticks: Option<u32>,
}

/// The settings `frame.sim.*` that bound catching up and dropping time.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.sim_settings", version = 1, default)]
#[settings(domain = "frame.sim", group = none)]
pub struct FrameSimSettings {
    /// The real time one lot of catching up covers; the rule `auto` of
    /// `max_ticks_per_job` turns it into steps at the rate of the track.
    #[reflect(range(1..=10000), unit = "ms")]
    #[setting(default = 67, machine = none,
              origin = "to_measure: bench/frame-pipeline (TM-F4); two lots of it, about 133 ms of lag tolerated, at the low end of the published defaults, since time caught up after a hitch is lag shown to the player",
              scope = track, sources = "project, session", writer = author,
              takes_effect = reload(resource("frame_slots"), reason = "the ring of the track and its bounds of catching up are taken at its next lot of service"))]
    pub catchup_span_ms: u32,

    /// The most steps one lot plays. Empty (`{}` in a file, `null` in JSON): the rule `auto`,
    /// the steps that cover `catchup_span_ms` at the rate of the track, at least one and at
    /// most the upper bound.
    #[reflect(range(1..=MAX_TICKS_PER_JOB_MOST), unit = "ticks")]
    #[setting(default = None, machine = none,
              origin = "to_measure: bench/frame-pipeline; empty is the rule auto, the same real time caught up per lot at any rate",
              scope = track, sources = "project, session", writer = author,
              takes_effect = reload(resource("frame_slots"), reason = "the ring of the track and its bounds of catching up are taken at its next lot of service"))]
    pub max_ticks_per_job: Option<u32>,

    /// The most steps due and not begun before the rest is dropped. Empty (`{}` in a file,
    /// `null` in JSON): the rule `auto`, `backlog_lots` lots of `max_ticks_per_job`.
    #[reflect(range(1..=MAX_BACKLOG_TICKS_MOST), unit = "ticks")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule auto, backlog_lots lots of catching up",
              scope = track, sources = "project, session", writer = author,
              takes_effect = reload(resource("frame_slots"), reason = "the ring of the track and its bounds of catching up are taken at its next lot of service"))]
    pub max_backlog_ticks: Option<u32>,

    /// The lots of catching up a track may lag before it drops time: the factor of the rule
    /// `auto` of `max_backlog_ticks`.
    #[reflect(range(1..=16), unit = "count(lots)")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: two lots of catching up of lag tolerated before time is dropped",
              scope = track, sources = "project, scene, session", writer = author,
              takes_effect = reload(resource("frame_slots"), reason = "the ring of the track and its bounds of catching up are taken at its next lot of service"))]
    pub backlog_lots: u32,
}

/// The settings `frame.sim.variable.*`: the bounds of a variable step.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.variable_step_settings", version = 1, default)]
#[settings(domain = "frame.sim.variable", group = none)]
pub struct FrameVariableStepSettings {
    /// A variable step lasts at least the nominal step divided by this: it refuses only a
    /// step of almost no duration.
    #[reflect(range(1..=4096), unit = "none")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: a sixty-fourth of a step at 120 per second is 0.13 ms, 7 680 images per second: the bound cuts no real image",
              scope = track, simulation, sources = "project", writer = author,
              takes_effect = next_boundary)]
    pub min_step_fraction: u32,

    /// A variable step lasts at most this many nominal steps. Empty (`{}` in a file, `null`
    /// in JSON): the rule `auto`, `max_ticks_per_job` of the track.
    #[reflect(range(1..=MAX_TICKS_PER_JOB_MOST), unit = "ticks")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule auto, never more than a lot of catching up",
              scope = track, simulation, sources = "project", writer = author,
              takes_effect = next_boundary)]
    pub max_step_ticks: Option<u32>,
}

/// The settings `frame.lockstep.*`: frame by frame.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.lockstep_settings", version = 1, default)]
#[settings(domain = "frame.lockstep", group = none)]
pub struct FrameLockstepSettings {
    /// The steps of each image in lockstep. Empty (`{}` in a file, `null` in JSON): the rule
    /// `auto`, the whole number nearest to the ratio of the rate of the track to the rate of
    /// the master stage, at least one and at most the upper bound.
    #[reflect(range(1..=1024), unit = "ticks")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule auto, a whole number of steps per image",
              scope = track, simulation, sources = "project, session", writer = author,
              takes_effect = reload(resource("track_clock"), reason = "the steps per image are taken with a new anchor of the clock, at the next lot of service of the track"))]
    pub substeps: Option<u32>,
}

/// The settings `frame.settings.*`: the way of the settings to the worlds and the stages.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.mailbox_settings", version = 1, default)]
#[settings(domain = "frame.settings", group = none)]
pub struct FrameMailboxSettings {
    /// The versions of the settings the mailbox of a track or a stage holds; past them, the
    /// back-pressure holds the main track's service lot back.
    #[reflect(range(2..=1024), unit = "count(versions)")]
    #[setting(default = 8, machine = none,
              origin = "reasoning: eight places cover a track whose lot lasts eight lots of the main track; past them the back-pressure says so",
              sources = "project, session", writer = author,
              takes_effect = reload(host, reason = "the conductor reads it when it is made"))]
    pub mailbox_slots: u16,
}

/// The settings `frame.clock.*`: an external source of time.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.clock_source_settings", version = 1, default)]
#[settings(domain = "frame.clock", group = none)]
pub struct FrameClockSourceSettings {
    /// The periods of the source without a beat after which it is lost and its tracks fall
    /// back to real time.
    #[reflect(range(1..=1000), unit = "count(beats)")]
    #[setting(default = 4, machine = none,
              origin = "to_measure: prep-image-par-image and the bench of the real source; four beats missed in a row are a lost source, not a jitter",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the conductor reads it when it is made"))]
    pub external_timeout_periods: u32,
}

/// The settings `frame.output.*` that the conductor reads.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.output_settings", version = 1, default)]
#[settings(domain = "frame.output", group = none)]
pub struct FrameOutputSettings {
    /// The output stage that locks the phase of the simulation, by the name key of the stage:
    /// the main stage by default. A text that is no name key is refused when it is written; a
    /// key that no living stage has gives the main stage, or the first stage when there is no
    /// main one.
    #[setting(default = MAIN_OUTPUT, machine = none,
              origin = "reasoning: one stage locks the phase of the simulation, the main one unless named",
              sources = "project, session", writer = author,
              takes_effect = reload(host, reason = "the conductor reads it when it is made"))]
    pub phase_master: NameKey,
}

/// The settings `frame.pacing.*` that the conductor reads.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.pacing_settings", version = 1, default)]
#[settings(domain = "frame.pacing", group = none)]
pub struct FramePacingSettings {
    /// Whether the markers of the pacing of the images are placed.
    #[setting(default = true, machine = none,
              origin = "reasoning: the markers are always placed, so that the measure of latency exists everywhere",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the conductor reads it when it is made"))]
    pub markers: bool,
}

/// The settings `frame.wait.*` that a host reads when it builds the wait of the conductor.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.wait_settings", version = 1, default)]
#[settings(domain = "frame.wait", group = none)]
pub struct FrameWaitSettings {
    /// The wakes over which the precision of the wait is measured, a sliding window.
    #[reflect(range(64..=65536), unit = "count(wakes)")]
    #[setting(default = 1024, machine = none,
              origin = "reasoning: about a thousand wakes leave the 99.9th centile one wake of its own",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the waiter reserves its window when the host builds it"))]
    pub precision_window: u32,

    /// Under Windows and Xbox, the longest sleep of a helper of the wait, which reads the
    /// stop between two: what closing the wait waits at most.
    #[reflect(range(1..=1000), unit = "ms")]
    #[setting(default = 50, machine = none,
              origin = "reasoning: a helper reads the stop often enough that closing the wait is never felt",
              sources = "platform", writer = author,
              takes_effect = reload(host, reason = "the helpers take their slice when the host builds the waiter"))]
    pub helper_slice_ms: u32,
}

/// Every set of settings the conductor reads, at the values the host resolved; its
/// `Default` is that of each set, the defaults declared above. `FrameSettings::read` turns it
/// into the conductor's values, and checks them.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct FrameConductorSettings {
    /// `frame.clock_mode`, `frame.time_scale`.
    pub time: FrameTimeSettings,
    /// `frame.tracks.*`.
    pub tracks: FrameTracksSettings,
    /// `frame.pipeline.*`.
    pub pipeline: FramePipelineSettings,
    /// `frame.sim.*`.
    pub sim: FrameSimSettings,
    /// `frame.sim.variable.*`.
    pub variable: FrameVariableStepSettings,
    /// `frame.lockstep.*`.
    pub lockstep: FrameLockstepSettings,
    /// `frame.settings.*`.
    pub mailbox: FrameMailboxSettings,
    /// `frame.clock.*`.
    pub clock_source: FrameClockSourceSettings,
    /// `frame.output.*`.
    pub output: FrameOutputSettings,
    /// `frame.pacing.*`.
    pub pacing: FramePacingSettings,
    /// `frame.wait.*`.
    pub wait: FrameWaitSettings,
}

#[cfg(test)]
mod tests {
    use t3dd_settings::{ReloadTarget, SettingSetDecl, TakesEffect};

    use super::*;
    use crate::step::{FRAME_SLOTS, TRACK_CLOCK};

    /// Every set the conductor reads.
    const SETS: [&SettingSetDecl; 11] = [
        FrameTimeSettings::DECL,
        FrameTracksSettings::DECL,
        FramePipelineSettings::DECL,
        FrameSimSettings::DECL,
        FrameVariableStepSettings::DECL,
        FrameLockstepSettings::DECL,
        FrameMailboxSettings::DECL,
        FrameClockSourceSettings::DECL,
        FrameOutputSettings::DECL,
        FramePacingSettings::DECL,
        FrameWaitSettings::DECL,
    ];

    /// The settings whose §9 says already that they take effect when the host starts.
    const AT_START_BY_THE_DESIGN: [&str; 3] = [
        "frame.tracks.initial",
        "frame.wait.precision_window",
        "frame.wait.helper_slice_ms",
    ];

    /// The nine settings of the clock of a track, and when each takes effect (§9): three at the
    /// next boundary, five with the ring of the track, one with a new anchor of its clock.
    const OF_THE_CLOCK: [(&str, TakesEffectAt); 9] = [
        ("frame.time_scale", TakesEffectAt::Boundary),
        (
            "frame.sim.variable.min_step_fraction",
            TakesEffectAt::Boundary,
        ),
        ("frame.sim.variable.max_step_ticks", TakesEffectAt::Boundary),
        (
            "frame.sim.catchup_span_ms",
            TakesEffectAt::Reload(FRAME_SLOTS),
        ),
        (
            "frame.sim.max_ticks_per_job",
            TakesEffectAt::Reload(FRAME_SLOTS),
        ),
        (
            "frame.sim.max_backlog_ticks",
            TakesEffectAt::Reload(FRAME_SLOTS),
        ),
        ("frame.sim.backlog_lots", TakesEffectAt::Reload(FRAME_SLOTS)),
        (
            "frame.pipeline.max_pending_ticks",
            TakesEffectAt::Reload(FRAME_SLOTS),
        ),
        (
            "frame.lockstep.substeps",
            TakesEffectAt::Reload(TRACK_CLOCK),
        ),
    ];

    /// When a setting of the clock takes effect.
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum TakesEffectAt {
        Boundary,
        Reload(ReloadTarget),
    }

    /// The ten settings the conductor reads when it is made take effect when the host starts,
    /// none promising an effect it does not have (amendment 11 point 51 (e)); the nine of the
    /// clock of a track take effect as the §9 says, by the resources the loop reloads
    /// (amendment 13 point 98 (b)).
    #[test]
    fn each_setting_takes_effect_when_the_conductor_is_made() {
        let (mut at_start, mut of_the_clock) = (0, 0);
        for set in SETS {
            for setting in set.settings {
                if let Some(&(_, at)) = OF_THE_CLOCK.iter().find(|(name, _)| *name == setting.name)
                {
                    of_the_clock += 1;
                    let taken = match setting.takes_effect {
                        TakesEffect::NextBoundary => TakesEffectAt::Boundary,
                        TakesEffect::Reload { target, .. } => TakesEffectAt::Reload(target),
                        TakesEffect::Build { .. } => panic!("{} at the build", setting.name),
                    };
                    assert_eq!(taken, at, "{}", setting.name);
                    continue;
                }
                at_start += 1;
                let TakesEffect::Reload { target, reason } = setting.takes_effect else {
                    panic!(
                        "{} takes effect before the conductor reads it",
                        setting.name
                    );
                };
                assert_eq!(target, ReloadTarget::Host, "{}", setting.name);
                if !AT_START_BY_THE_DESIGN.contains(&setting.name) {
                    assert_eq!(
                        reason, "the conductor reads it when it is made",
                        "{}",
                        setting.name
                    );
                }
            }
        }
        assert_eq!(
            at_start, 10,
            "the settings the conductor reads when it is made"
        );
        assert_eq!(of_the_clock, 9, "the settings of the clock of a track");
    }
}
