//! The settings the conductor reads (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9): each default and each bound is
//! written once, here, and `FrameSettings::read` turns them into the plain values of the
//! conductor. The nine settings of the clock of a track take effect as the §9 says: three at the
//! next boundary of the track, the others when the loop reloads the ring or the clock of the
//! track, at its next lot of service. A setting whose `auto` rule reads the rate of a track is
//! optional, empty by default: empty is the rule, which the conductor applies track by track with
//! the rate of the track, within the bounds declared here. Until a set declares
//! `frame.sim.rate_hz` and makes them derived defaults, the word `auto` is refused for them: their
//! empty value is written `{}` in a file and `null` in JSON.

use t3dd_base::{NameKey, Rate};
use t3dd_reflect::Reflect;
use t3dd_settings::fact_names;
use t3dd_settings::{
    CombinationError, FactView, SettingSetValue, SettingType, SettingValue, Settings,
};

use crate::clock::{ClockMode, StepMode};
use crate::conductor::{MAIN_OUTPUT, WaitMethod, room_within_limit};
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

/// The name of `frame.sim.rate_hz`, which the rules of the settings of other modules read: the
/// name its declaration holds, never a copy of it (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 54, point 1).
pub const SIM_RATE_SETTING: &str = FrameSimSettings::RATE_HZ_NAME;

/// Setting bound (frame.sim.rate_hz): the fewest steps per second of a track, one.
pub const SIM_RATE_LOWEST: Rate = Rate::whole(1);

/// Setting bound (frame.sim.rate_hz): the most steps per second of a track.
pub const SIM_RATE_HIGHEST: Rate = Rate::whole(1000);

/// Setting default (frame.sim.rate_hz): the steps per second of a new game, the decision of the
/// maintainer (DEC-116, question 1).
pub const SIM_RATE_DEFAULT: Rate = Rate::whole(120);

/// Setting default (frame.wait.method): the systems (values of the fact `os`) where the
/// conductor waits by helpers, `park_timeout` waiting there only in whole milliseconds, until
/// the boundary crate of their timers exists; every other system parks.
pub const HELPER_SLEEP_ON: &[&str] = &["windows", "xbox"];

/// Setting default (frame.wait.spin_margin_us): no spin; measured on the measuring machine
/// (Q-W1, `bench/resultats/P1/prep-frame-attente.json`), no margin from 25 to 500 µs brings
/// the 99th centile under 50 µs, and 500 µs costs 36 % of a core at a deadline of 1 ms.
pub const SPIN_MARGIN_US_DEFAULT: u64 = 0;

/// `frame.wait.method`: helpers under the systems that need them, a park everywhere else; a
/// fact absent names no system, and parks.
fn wait_method_rule(view: &FactView<'_>) -> SettingValue {
    let os = view.text(t3dd_settings::fact_names::OS).unwrap_or_default();
    let method = if HELPER_SLEEP_ON.contains(&os) {
        WaitMethod::HelperSleep
    } else {
        WaitMethod::Park
    };
    method.to_value()
}

/// `frame.wait.spin_margin_us`: no margin on any system until its measure says better.
fn wait_margin_rule(_view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(SPIN_MARGIN_US_DEFAULT)
}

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
              takes_effect = next_boundary)]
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
    /// as many as there are identifiers of a track. A limit lowered removes no track: no track is
    /// added until fewer live than it.
    #[reflect(range(1..=u16::MAX), unit = "count(tracks)")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: a guard against a creation without end",
              sources = "project", writer = author,
              takes_effect = reload(resource("completion_port"), reason = "the completion port is reserved for it off the frame, the port before let go when no lot is in flight through it"))]
    pub limit: u16,
}

/// The settings a room at start above the most tracks puts in cause.
const TRACKS_IN_CAUSE: &[&str] = &[
    FrameTracksSettings::INITIAL_NAME,
    FrameTracksSettings::LIMIT_NAME,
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

    /// What a trim keeps of the room of each lane of a free slot of the track, in thousandths of
    /// what the lane held at its last lot, its need: the rest goes back to the system, on a
    /// worker, at the lot of service that trims.
    #[reflect(range(0..=1000), unit = "count(thousandths)")]
    #[setting(default = 1000, machine = none,
              origin = "reasoning: a trim gives back what passes the need of the last lot of each free slot, so that a lot of the same size allocates nothing after; a project that wants everything back for a track set aside lowers it",
              scope = track, sources = "project, user", writer = author,
              takes_effect = next_boundary)]
    pub trim_keep_permille: u32,
}

/// The settings `frame.sim.*` that bound catching up and dropping time.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.sim_settings", version = 1, default)]
#[settings(domain = "frame.sim", group = none, check = sim_valid)]
pub struct FrameSimSettings {
    /// The steps per second of the track: a whole number or an exact fraction (`120`,
    /// `30000/1001`), from 1 to 1 000; a decimal number is refused, the fraction given as a
    /// hint. A new rate holds from the first step after the lot of service that takes it.
    #[reflect(unit = "Hz")]
    #[setting(default = SIM_RATE_DEFAULT, machine = none,
              origin = "reasoning: decision of the maintainer, DEC-116 (question 1); C-7 is measured at this rate",
              scope = track, simulation, sources = "project, platform, scene, session", writer = author,
              takes_effect = reload(resource("track_clock"), reason = "the step duration changes only with a new anchor"))]
    pub rate_hz: Rate,

    /// How long a step lasts: `fixed`, the nominal step of the rate, or `variable`, the real
    /// time elapsed at the speed of the track, one step per image.
    #[setting(default = StepMode::Fixed, machine = none,
              origin = "reasoning: an exact replay records only commands and inputs (EX-11)",
              scope = track, simulation, sources = "project, session", writer = author,
              takes_effect = next_boundary)]
    pub step_mode: StepMode,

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

/// The settings a rate outside its bounds puts in cause.
const RATE_IN_CAUSE: &[&str] = &[FrameSimSettings::RATE_HZ_NAME];

/// The check of the set `frame.sim`: the rate within its bounds, which a `Rate` holds in the
/// check of its set.
fn sim_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    match set.read(FrameSimSettings::RATE_HZ.field) {
        SettingValue::Rate(rate) if !rate_within_bounds(rate) => Err(CombinationError {
            settings: RATE_IN_CAUSE,
            reason: t3dd_base::joined_text!(
                "the steps per second of a track lie outside the bounds `setting.describe ",
                FrameSimSettings::RATE_HZ_NAME,
                "` gives"
            ),
        }),
        _ => Ok(()),
    }
}

/// Whether `rate` lies within `SIM_RATE_LOWEST` and `SIM_RATE_HIGHEST`, the bounds the
/// declaration of `frame.sim.rate_hz` gives, by exact products: what a track asked at another rate
/// than the main track's is held to (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 59).
pub fn rate_within_bounds(rate: Rate) -> bool {
    rate_between(rate, SIM_RATE_LOWEST, SIM_RATE_HIGHEST)
}

/// Whether `rate` lies within `lowest` and `highest`, by exact products: the bounds of a rate
/// setting, which a `Rate` holds in the check of its set.
pub(crate) fn rate_between(rate: Rate, lowest: Rate, highest: Rate) -> bool {
    // `a.num × b.den`: `a ≤ b` exactly when `cross(a, b) ≤ cross(b, a)`, the denominators
    // positive.
    let cross = |a: Rate, b: Rate| u64::from(a.num()) * u64::from(b.den());
    cross(lowest, rate) <= cross(rate, lowest) && cross(rate, highest) <= cross(highest, rate)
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
    /// main one. Changed in play, the conductor reads it in the copies of the main track at the
    /// next boundary, and each track takes its steps per image and the order of the stages again
    /// as when a stage is added.
    #[setting(default = MAIN_OUTPUT, machine = none,
              origin = "reasoning: one stage locks the phase of the simulation, the main one unless named",
              sources = "project, session", writer = author,
              takes_effect = next_boundary)]
    pub phase_master: NameKey,
    /// How long a stage that may skip goes without being shown before it counts as hidden (a
    /// window reduced, a view nobody shows), beside `hidden_after_periods` of its own periods:
    /// every image launched, or a rest for want of news, shows it, and a stage at rest is never
    /// hidden. A hidden stage costs nothing more: its runs of publications close, and it receives
    /// the whole scene when it draws again (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 38 point 2 (i)).
    #[reflect(range(1..=600_000), unit = "ms")]
    #[setting(default = 500, machine = none,
              origin = "reasoning: half a second without being shown is no drawing a person follows, and bounds what a hidden stage costs; a stage slower than that is judged on its own periods",
              sources = "project, session", writer = author,
              takes_effect = reload(host, reason = "the conductor reads it when it is made"))]
    pub hidden_after_ms: u32,
    /// The periods of its own a stage that may skip goes without being shown, past which, and
    /// past `hidden_after_ms`, it counts as hidden: one image late is a stage that lags, two in a
    /// row one that no longer draws at its cadence. At least two: at one, an image a hair late
    /// would hide a stage that draws (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 38 point 9).
    #[reflect(range(2..=1000), unit = "count(periods)")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: one image late is a stage that lags; two in a row, one that no longer draws at its cadence",
              sources = "project, session", writer = author,
              takes_effect = reload(host, reason = "the conductor reads it when it is made"))]
    pub hidden_after_periods: u32,
    /// The new names of output stages the conductor puts in the table of names of the process at
    /// most: a name never leaves that table while the process lives, and a module may add and
    /// remove stages of new names without end. Past it, a stage of a new name is added all the
    /// same, its name not said: empty in `frame.status`, missing in `frame.output_added`, counted
    /// there (`stage_names_not_kept`), and the first one said in the journal. A name the table
    /// knows already is never counted.
    #[reflect(range(1..=1_048_576), unit = "count(names)")]
    #[setting(default = 65_536, machine = none,
              origin = "reasoning: a guard against names without end, as many as the places of the output stages, so that a stage in every place keeps its name",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the conductor reads it when it is made"))]
    pub names_limit: u32,
    /// How long after the graph of a stage a module replaces was put off the conductor tries its
    /// exchange again at the latest: a worker held the place of the graph an instant more, or the
    /// list of the graphs retired was full. It tries at each of its cycles, this one included; at
    /// rest, this delay alone brings it. The graph before draws meanwhile.
    #[reflect(range(1..=1000), unit = "ms")]
    #[setting(default = 1, machine = none,
              origin = "reasoning: a worker holds the place an instant only; a millisecond wakes a conductor at rest without a busy loop",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the conductor reads it when it is made"))]
    pub graph_retry_ms: u32,
}

/// The settings `frame.output.*` of the board of the outputs (`OutputBoard`): its places of
/// activity, read when a stage is added, and the requests of stages and of graphs it holds in
/// flight, read when it is made.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.output_board_settings", version = 1, default)]
#[settings(domain = "frame.output", group = none)]
pub struct OutputBoardSettings {
    /// The places of activity of an output stage: the modules that hold the image of the stage
    /// moving (a camera, the effects, the interface, the accumulation of the render) each take
    /// one, given back when their key drops at the end of their module. Reserved when the stage
    /// is added: no allocation when a place is taken. Past them, a module is refused
    /// (`frame.activity_holders_full`) and draws by its requests.
    #[reflect(range(1..=1024), unit = "count(holders)")]
    #[setting(default = 32, machine = none,
              origin = "reasoning: a few modules per stage hold an activity (camera, effects, interface, temporal render), and each place comes back when its key drops at the end of its module: stops and restarts never use them up (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md amendment 22 point 3)",
              scope = output, sources = "project", writer = author,
              takes_effect = reload(resource("output_activity"), reason = "the places of a stage are reserved when the stage is added"))]
    pub activity_holders_max: u32,

    /// The requests of an output stage in flight on the board: asked by a module
    /// (`OutputBoard::add_stage`) and whose answer the module has not read yet. It bounds the
    /// queue of the requests and their cases of answer together, never the stages alive: a case
    /// comes back as soon as its module reads the answer. Past it, the request comes back whole
    /// to its module, which asks again at its next point of service. Not in effect yet: the board
    /// keeps the declared value.
    #[reflect(range(1..=256), unit = "count(requests)")]
    #[setting(default = 16, machine = none,
              origin = "reasoning: an editor that opens its layout again asks its main window and its floating panels at once, about half a dozen, doubled for the margin; a request past the bound comes back to its module, which asks again, never lost (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md amendment 39 point 8)",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "not in effect yet: the board keeps the declared value, its queue reserved when it is made"))]
    pub stage_requests_max: u32,

    /// The graphs in flight on the board that replace the one of an output stage: deposited by a
    /// module (`OutputBoard::replace_graph`) and whose answer the module has not read yet. It
    /// bounds the queue of the requests and their cases of answer together. Past it, the graph
    /// comes back whole to its module, which deposits it again at its next point of service. Not
    /// in effect yet: the board keeps the declared value.
    #[reflect(range(1..=256), unit = "count(requests)")]
    #[setting(default = 16, machine = none,
              origin = "reasoning: a change of the level of rendering compiles the graph of every window again at once, as many as the requests of stages frame.output.stage_requests_max bounds; a graph past the bound comes back to its module, never lost",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "not in effect yet: the board keeps the declared value, its queue reserved when it is made"))]
    pub graph_requests_max: u32,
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

    /// Without a worker of the frame or of the service, the longest the conductor plays their
    /// tasks itself in one go, before it looks again at its port and at the stop: a lot that came
    /// back, or a stop asked, waits at most this long (plus the task in play), even while tasks
    /// keep coming. Changed in play, it takes effect at the next boundary, without making the
    /// wait again.
    #[reflect(range(50..=50000), unit = "us")]
    #[setting(default = 500, machine = none,
              origin = "to_measure: the loop without a worker, docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md amendment 34; reasoning: a lot back is taken within half a millisecond, a sixteenth of a step at 120 steps a second, while a turn of the pump of a participant costs a few microseconds, about 1 % of a slice",
              sources = "project, platform", writer = author,
              takes_effect = next_boundary)]
    pub play_slice_us: u32,

    /// How the conductor waits for its next deadline: `park`, `park_then_spin`, `helper_sleep`
    /// or `futex_deadline` (Linux and Android). By default, the rule of the system: helpers
    /// under Windows and Xbox, a park elsewhere. A method the system does not carry is refused
    /// when the host builds the wait (`frame.wait_method_unavailable`).
    #[setting(default = derived(wait_method_rule, reads = [fact_names::OS]),
              origin = "to_measure: bench/prep-frame-attente (Q-W1)",
              sources = "platform", writer = author,
              takes_effect = next_boundary)]
    pub method: WaitMethod,

    /// The margin before a deadline the method `park_then_spin` spins over, after its park.
    #[reflect(range(0..=2000), unit = "us")]
    #[setting(default = derived(wait_margin_rule, reads = [fact_names::OS]),
              origin = "measure: bench/resultats/P1/prep-frame-attente.json (Q-W1, the measuring machine only): no margin from 25 to 500 us brings the 99th centile under 50 us, and 500 us costs 36 % of a core at a deadline of 1 ms; the other platforms: to_measure",
              sources = "platform", writer = author,
              takes_effect = next_boundary)]
    pub spin_margin_us: u32,

    /// The timer slack of the conductor's thread, which the system may add to each of its
    /// timed sleeps to group its wakes (Linux and Android): 0 keeps the slack of the system.
    /// Posed on the conductor's thread when the host makes it and when it changes; a system
    /// that has no such slack leaves it unposed and says so in the journal.
    #[reflect(range(0..=TIMER_SLACK_MOST_NS), unit = "ns")]
    #[setting(default = 0, machine = none,
              origin = "reasoning: the slack the thread inherits (50 us for the first process of Linux) is kept until a measure asks another; to_measure: the Linux part of bench/prep-frame-attente (B1)",
              sources = "platform", writer = author,
              takes_effect = next_boundary)]
    pub timer_slack_ns: u32,
}

/// Setting bound (frame.wait.timer_slack_ns): one millisecond, past which the slack would add
/// more than a step at 1 000 steps a second, the highest rate.
pub const TIMER_SLACK_MOST_NS: u32 = 1_000_000;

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

/// Every set the conductor reads when it is made, as this crate declares them: inside the crate
/// alone, read by the tests that check each of its settings; a host reads `SETTING_SETS`.
#[cfg(test)]
pub(crate) const CONDUCTOR_SETS: &[&t3dd_settings::SettingSetDecl] = &[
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

#[cfg(test)]
mod tests {
    use t3dd_settings::{ReloadTarget, TakesEffect};

    use super::*;
    use crate::conductor::COMPLETION_PORT;
    use crate::step::{FRAME_SLOTS, TRACK_CLOCK};

    /// The settings whose §9 says already that they take effect when the host starts.
    const AT_START_BY_THE_DESIGN: [&str; 3] = [
        FrameTracksSettings::INITIAL_NAME,
        FrameWaitSettings::PRECISION_WINDOW_NAME,
        FrameWaitSettings::HELPER_SLICE_MS_NAME,
    ];

    /// The eleven settings of the clock of a track, the four of the wait, the one of the trim of
    /// the ring, the phase master, the clock mode and the most tracks, and when each takes effect
    /// (§9): eleven at the next boundary, five with the ring of the track, two with a new anchor of
    /// its clock, one with the port of end.
    const OF_THE_CLOCK: [(&str, TakesEffectAt); 19] = [
        (
            FrameSimSettings::RATE_HZ_NAME,
            TakesEffectAt::Reload(TRACK_CLOCK),
        ),
        (FrameSimSettings::STEP_MODE_NAME, TakesEffectAt::Boundary),
        (FrameWaitSettings::METHOD_NAME, TakesEffectAt::Boundary),
        (
            FrameWaitSettings::SPIN_MARGIN_US_NAME,
            TakesEffectAt::Boundary,
        ),
        (
            FrameWaitSettings::PLAY_SLICE_US_NAME,
            TakesEffectAt::Boundary,
        ),
        (
            FrameWaitSettings::TIMER_SLACK_NS_NAME,
            TakesEffectAt::Boundary,
        ),
        // Read in the copies of the main track (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 14 point 135).
        (
            FrameOutputSettings::PHASE_MASTER_NAME,
            TakesEffectAt::Boundary,
        ),
        // Read in the copies of the main track, taken by each track at its next boundary (§9).
        (FrameTimeSettings::CLOCK_MODE_NAME, TakesEffectAt::Boundary),
        (FrameTimeSettings::TIME_SCALE_NAME, TakesEffectAt::Boundary),
        (
            FrameVariableStepSettings::MIN_STEP_FRACTION_NAME,
            TakesEffectAt::Boundary,
        ),
        (
            FrameVariableStepSettings::MAX_STEP_TICKS_NAME,
            TakesEffectAt::Boundary,
        ),
        (
            FrameSimSettings::CATCHUP_SPAN_MS_NAME,
            TakesEffectAt::Reload(FRAME_SLOTS),
        ),
        (
            FrameSimSettings::MAX_TICKS_PER_JOB_NAME,
            TakesEffectAt::Reload(FRAME_SLOTS),
        ),
        (
            FrameSimSettings::MAX_BACKLOG_TICKS_NAME,
            TakesEffectAt::Reload(FRAME_SLOTS),
        ),
        (
            FrameSimSettings::BACKLOG_LOTS_NAME,
            TakesEffectAt::Reload(FRAME_SLOTS),
        ),
        (
            FramePipelineSettings::MAX_PENDING_TICKS_NAME,
            TakesEffectAt::Reload(FRAME_SLOTS),
        ),
        // Read by node S5 at the next trim (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 21 point 5 (d)).
        (
            FramePipelineSettings::TRIM_KEEP_PERMILLE_NAME,
            TakesEffectAt::Boundary,
        ),
        (
            FrameLockstepSettings::SUBSTEPS_NAME,
            TakesEffectAt::Reload(TRACK_CLOCK),
        ),
        // Reloaded while the loop runs: a port of end reserved for it (§9).
        (
            FrameTracksSettings::LIMIT_NAME,
            TakesEffectAt::Reload(COMPLETION_PORT),
        ),
    ];

    /// When a setting of the clock takes effect.
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum TakesEffectAt {
        Boundary,
        Reload(ReloadTarget),
    }

    /// The eleven settings the conductor reads when it is made take effect when the host starts,
    /// none promising an effect it does not have; the nine of the
    /// clock of a track, the clock mode and the most tracks take effect as the §9 says, by the
    /// resources the loop reloads, and the share a trim keeps at the next trim.
    #[test]
    fn each_setting_takes_effect_when_the_conductor_is_made() {
        let (mut at_start, mut of_the_clock) = (0, 0);
        for set in CONDUCTOR_SETS {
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
            at_start, 11,
            "the settings the conductor reads when it is made"
        );
        assert_eq!(
            of_the_clock, 19,
            "the settings of the clock of a track, of the wait, of the trim of the ring, the phase master, the clock mode and the most tracks"
        );
    }
}
