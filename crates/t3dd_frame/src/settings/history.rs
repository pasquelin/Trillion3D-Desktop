//! The settings of the blend an output stage plays (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9, §3.14): how
//! long the blend of the interpolation lasts when its case or the display changes. It is a
//! duration, the same time on screen at any rate, turned into steps of the track whose image
//! is drawn by its rule `auto`, or a number of steps the author writes. The helpers of the
//! wait of the conductor under Windows and Xbox, which the host reads when it builds that
//! wait. And the two inscriptions of the sets `frame.*` of the crate: every set, to show them
//! in a host that runs no conductor; the sets whose every setting has a reader, for a host that
//! runs one.

use t3dd_base::{MS_PER_SECOND, Rate};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    CombinationError, SettingSetDecl, SettingSetValue, Settings, SettingsBuilder, SettingsError,
};

use super::{
    FrameCadenceSettings, FrameChannelSettings, FrameClockSourceSettings, FrameConsumerSettings,
    FrameFamilyBudgets, FrameFamilySettings, FrameIdleSettings, FrameInterpolationSettings,
    FrameLockstepSettings, FrameMailboxSettings, FrameOutputRateSettings, FrameOutputSettings,
    FramePacingSettings, FramePipelineSettings, FramePublishProbeSettings, FramePublishSettings,
    FrameReloadSettings, FrameServiceSettings, FrameSimSettings, FrameTimeSettings,
    FrameTracksSettings, FrameVariableStepSettings, FrameWaitSettings, OutputBoardSettings,
};
use crate::step::FRAME_MODULE;

/// The name of the set of keys of `frame.family.*.budget_permille`: one key per family of
/// systems the host knows. The host declares it, with its families or none, before it
/// inscribes the sets `frame.*`; a host with no family declares it empty, and shows no budget.
pub const FAMILY_KEYS: &str = "frame_families";

/// Every set `frame.*` this crate declares, once each, in the order `declare_sets_to_show`
/// inscribes them: the list a host reads, never copied. A set enters it in the work that
/// declares it.
pub static SETTING_SETS: &[&SettingSetDecl] = &[
    FrameTimeSettings::DECL,
    FrameTracksSettings::DECL,
    FramePipelineSettings::DECL,
    FrameSimSettings::DECL,
    FrameVariableStepSettings::DECL,
    FrameLockstepSettings::DECL,
    FrameMailboxSettings::DECL,
    FrameClockSourceSettings::DECL,
    FrameOutputSettings::DECL,
    OutputBoardSettings::DECL,
    FramePacingSettings::DECL,
    FrameWaitSettings::DECL,
    FrameFamilySettings::DECL,
    FrameFamilyBudgets::DECL,
    FrameReloadSettings::DECL,
    FrameServiceSettings::DECL,
    FrameIdleSettings::DECL,
    FramePublishSettings::DECL,
    FramePublishProbeSettings::DECL,
    FrameInterpolationSettings::DECL,
    FrameInterpolationBlendSettings::DECL,
    FrameCadenceSettings::DECL,
    FrameOutputRateSettings::DECL,
    FrameWaitHelperSettings::DECL,
    FrameConsumerSettings::DECL,
    FrameChannelSettings::DECL,
    FrameCommandSettings::DECL,
    FrameHistorySettings::DECL,
    FrameFingerprintSettings::DECL,
    FrameRunSettings::DECL,
    #[cfg(feature = "paired-tracks")]
    super::FramePairingSettings::DECL,
    #[cfg(feature = "rollback")]
    super::FrameEffectsSettings::DECL,
    #[cfg(feature = "rollback")]
    super::FrameResimSettings::DECL,
    #[cfg(feature = "rollback")]
    super::FrameRewindSettings::DECL,
    #[cfg(feature = "rollback")]
    super::FrameRollbackSettings::DECL,
];

/// Declares every set of `SETTING_SETS` in `builder`, under the module `frame`, and nothing
/// else, for a host with no conductor and no track: the settings there are checked and shown,
/// and no value of the scope `track` can be set, for want of a track. A host that runs a
/// conductor does not call it: it inscribes only the sets whose every setting has a reader at
/// its scope.
///
/// The host declares the set of keys `FAMILY_KEYS` in `builder` before, with the families it
/// knows, none if it has none: the budget of each family is a setting per key of it.
///
/// # Errors
///
/// What the builder refuses (a name declared twice, a set of keys not declared before).
pub fn declare_sets_to_show(builder: &mut SettingsBuilder) -> Result<(), SettingsError> {
    for decl in SETTING_SETS {
        builder.add_set(FRAME_MODULE, decl)?;
    }
    Ok(())
}

/// The sets of `SETTING_SETS` a host that runs a conductor inscribes: those whose every setting
/// has a reader at its scope — a setting of the scope `track` read by each track in the copies of
/// its world, one of the scope `output` by each stage, one of the scope `global` by the conductor
/// or by the host (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A14.119 (b), A20.204 and 208).
/// The list `declare_sets_to_run` inscribes, read
/// by the facade's test after it. Today it is every set, never a second list written: each has its
/// reader, but for one kept in it, as decided, option (a)
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A69.6),
/// because the window of settings of the editor shows it through its host and its reader comes with
/// its work, `FramePublishProbeSettings` (no probe of the copies runs before it).
pub static SETS_TO_RUN: &[&SettingSetDecl] = SETTING_SETS;

/// Declares every set of `SETS_TO_RUN` in `builder`, under the module `frame`, and nothing else,
/// for a host that runs a conductor: the sets whose every setting has a reader there, and the one
/// that `SETS_TO_RUN` keeps until its own is written.
///
/// The host declares the set of keys `FAMILY_KEYS` in `builder` before, with the families it
/// knows, none if it has none.
///
/// # Errors
///
/// What the builder refuses (a name declared twice, a set of keys not declared before), with
/// the set it refused, so that the host names it without searching the table again.
pub fn declare_sets_to_run(
    builder: &mut SettingsBuilder,
) -> Result<(), (&'static SettingSetDecl, SettingsError)> {
    for decl in SETS_TO_RUN {
        builder
            .add_set(FRAME_MODULE, decl)
            .map_err(|refused| (*decl, refused))?;
    }
    Ok(())
}

/// The steps that cover `span_ms` at `rate`, rounded to the nearest (a half up), within
/// `bounds`: `span_ms × num / (1 000 × den)`. With 67 ms, 8 steps at 120 per second, 4 at
/// 60, 16 at 240, 10 at 144. The one rule that turns the duration of a blend into steps.
fn steps_for_span(span_ms: u32, rate: Rate, bounds: core::ops::RangeInclusive<u32>) -> u32 {
    let per = MS_PER_SECOND * u64::from(rate.den());
    let product = u64::from(span_ms) * u64::from(rate.num());
    // One more when the remainder is half the divisor or more: the nearest, a half up.
    let rest = product % per;
    let steps = product / per + u64::from(rest >= per - rest);
    t3dd_base::saturated_u32_of(steps).clamp(*bounds.start(), *bounds.end())
}

/// The settings `frame.interpolation.blend_*`: the blend of the instants an output stage
/// shows when the case of its interpolation or its display changes, so that the image never
/// jumps.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.interpolation_blend_settings", version = 1, default)]
#[settings(domain = "frame.interpolation", group = none)]
pub struct FrameInterpolationBlendSettings {
    /// How long the blend lasts on screen, whatever the rate of the track: what its empty
    /// `blend_ticks` turns into steps.
    #[reflect(range(1..=10_000), unit = "ms")]
    #[setting(default = 67, machine = none,
              origin = "to_measure: bench/frame-pipeline (TM-R5: no jump of the instant shown when the case changes, at 60, 120, 144 and 240 per second); the blend of 8 steps at 120 steps a second, the default rate, which it leaves as it was",
              scope = output, sources = "project", writer = author,
              takes_effect = next_boundary)]
    pub blend_span_ms: u32,

    /// The steps the blend lasts. Empty (`{}` in a file, `null` in JSON): the rule `auto`,
    /// `blend_span_ms` turned into steps of the track whose image is drawn, rounded to the
    /// nearest, at least one.
    #[reflect(range(1..=1024), unit = "ticks")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule auto; a blend is what a person sees pass in time, so it lasts the same time on screen at any rate",
              scope = output, sources = "project", writer = author,
              takes_effect = next_boundary)]
    pub blend_ticks: Option<u32>,
}

impl FrameInterpolationBlendSettings {
    /// The steps of the blend for a track at `rate`: `blend_ticks` when written, its rule
    /// `auto` otherwise.
    pub fn ticks_at(&self, rate: Rate) -> u32 {
        self.blend_ticks
            .unwrap_or_else(|| steps_for_span(self.blend_span_ms, rate, Self::BLEND_TICKS_RANGE))
    }
}

/// The settings `frame.wait.helper_*` of the wait with helpers, the way the conductor waits
/// under Windows and Xbox: the helpers sleep to the deadline and wake the conductor.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.wait_helper_settings", version = 1, default)]
#[settings(domain = "frame.wait", group = none)]
pub struct FrameWaitHelperSettings {
    /// The helper threads of the wait: one sleeps to the deadline under way, a second takes at
    /// once a deadline brought forward meanwhile.
    #[reflect(range(1..=4), unit = "count(threads)")]
    #[setting(default = 2, machine = none,
              origin = "to_measure: B1, the part Windows of prep-frame-attente; a third helper serves only when two deadlines brought forward follow each other in one sleep",
              sources = "platform", writer = author,
              takes_effect = reload(host, reason = "the helpers are made when the host builds the wait"))]
    pub helper_threads: u32,
}

/// Fixed (limit): the highest bound of `frame.command.step_max` (2³²,
/// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9), and so of the
/// argument `steps` of `frame.step`: within 2⁵³, the argument reads as a JSON number.
pub const STEP_MAX_HIGHEST: u64 = 1 << 32;

/// The settings `frame.command.*`: the guards of the commands of control of a track
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9, A17.160).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.command_settings", version = 1, default)]
#[settings(domain = "frame.command", group = none)]
pub struct FrameCommandSettings {
    /// The most steps one `frame.step` plays: a longer call is refused, its range said. Read by
    /// the handler at the call, in the copy of the settings of the track at its boundary.
    #[reflect(range(1..=STEP_MAX_HIGHEST), unit = "ticks")]
    #[setting(default = 100_000, machine = none,
              origin = "reasoning: a guard against a command that would hold the track near a quarter of an hour at 120 steps a second (half an hour at 60); a script that wants more chains its calls",
              sources = "project, session", writer = author,
              takes_effect = next_boundary)]
    pub step_max: u64,
    /// How long a control waits, every track it holds waiting for what will not come (an image
    /// with no stage to draw it, a lost source), before it ends `frame.control_stalled`. A wait
    /// for the hour of a step never stalls, at any time scale. Read by the handler at the
    /// boundary that places the order, in the copy of the settings of the track: a change
    /// applies to the controls that begin after it.
    #[reflect(range(100..=3_600_000), unit = "ms")]
    #[setting(default = 5000, machine = none,
              origin = "reasoning: the time a window may stay hidden, or a source lost, before a command gives up; it depends on no cadence nor on the time scale, since a wait for the hour never stalls; ten times less than job.wait_max_ms (50 000), so that a caller through MCP learns it in the same call",
              sources = "project, session", writer = author,
              takes_effect = next_boundary)]
    pub hold_stall_ms: u64,
    /// The most steps one `frame.idle.check` plays: a longer call is refused, its range said.
    /// Read by the handler at the call, in the copy of the settings of the track at its
    /// boundary.
    #[reflect(range(1..=STEP_MAX_HIGHEST), unit = "ticks")]
    #[setting(default = 10_000, machine = none,
              origin = "reasoning: the bound of the argument ticks of frame.idle.check, which plays the steps it checks: a guard of duration, as frame.command.step_max",
              sources = "project, session", writer = author,
              takes_effect = next_boundary)]
    pub idle_check_max_ticks: u64,
}

/// The settings `frame.history.*`: how long the history of the steps of a track reaches back,
/// whether it notes their hours, and how much one read takes
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` and
/// `002-architecture-conducteur-et-lots.md` and `004-point-de-service-et-publication.md` and
/// `009-surface-de-commande.md` §9, `002-architecture-conducteur-et-lots.md` A14.128, A17.157, 160 and 163).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.history_settings", version = 1, default)]
#[settings(domain = "frame.history", group = none, check = history_settings_valid)]
pub struct FrameHistorySettings {
    /// How long the history of the steps of a track reaches back: its ring holds as many steps
    /// as the track plays in this time at its rate, reserved when the track is born.
    #[reflect(range(1_000..=600_000), unit = "ms")]
    #[setting(default = 16_000, machine = none,
              origin = "reasoning: a duration, not a count of records; enough for an agent that sees a hitch in frame.status to read again through frame.history.read the seconds around it",
              sources = "project", writer = author,
              takes_effect = reload(resource("frame_history"), reason = "rings are reserved for it"))]
    pub span_ms: u32,
    /// The most images a second the history of the images of a stage is reserved for: its ring
    /// holds `span_ms` of images at this rate, reserved once when the stage is added, so that
    /// no change of the rate of a display grows it. At a lower rate it reaches back further,
    /// past the ceiling a little less.
    #[reflect(range(30..=IMAGE_RATE_MOST_HZ), unit = "Hz")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: the highest bound of frame.output.rate_hz; the ring of the images is reserved for it once, so that no change of the rate of a display allocates",
              sources = "project", writer = author,
              takes_effect = reload(resource("frame_history"), reason = "rings are reserved for it"))]
    pub image_rate_ceiling_hz: u32,
    /// Whether the history notes the hour each step began at and the hour it ended at, and
    /// the conductor the time of each of its cycles: two reads of the clock per step, one per
    /// cycle; off, the words stay absent and nothing is read.
    #[setting(default = by_host(development = true, shipped = false), machine = none,
              origin = "reasoning: a developer reads the hours of the steps around a hitch; a game shipped pays no read of the clock for a history no one reads",
              sources = "project, session", writer = author,
              takes_effect = next_boundary)]
    pub step_times: bool,
    /// The records one `frame.history.read` gives when its call names no `limit`. At most
    /// `frame.history.read_limit_max`, checked by the declaration.
    #[reflect(range(1..=HISTORY_READ_MOST), unit = "count(records)")]
    #[setting(default = 240, machine = none,
              origin = "reasoning: two seconds of steps at the default rate (120 Hz), what an agent reads again around a hitch seen in frame.status",
              sources = "project, session", writer = author,
              takes_effect = next_boundary)]
    pub read_limit: u32,
    /// The most records one `frame.history.read` gives: a `limit` above is refused, its range
    /// said.
    #[reflect(range(1..=HISTORY_READ_MOST), unit = "count(records)")]
    #[setting(default = 16_000, machine = none,
              origin = "reasoning: a ring of images whole at the default (span_ms 16 000 times image_rate_ceiling_hz 1 000, over 1 000), read at once",
              sources = "project", writer = author,
              takes_effect = next_boundary)]
    pub read_limit_max: u32,
}

/// Setting bound (frame.run.stop_after_ticks, frame.run.stop_after_ms): 2⁶³, within the
/// counts and the instants of the loop.
pub const RUN_STOP_MOST: u64 = 1 << 63;

/// The settings `frame.run.*`: a loop that stops by itself after a count of steps of its main
/// track or a time, for a bench, a test or a capture
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9, A17.164). Read by the conductor in
/// the copies of the main track, only when a version is applied there; at 0, nothing is read at the
/// return of a lot nor added to its sleep.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.run_settings", version = 1, default)]
#[settings(domain = "frame.run", group = none)]
pub struct FrameRunSettings {
    /// The loop stops once its main track has played this many steps in the run, counted from
    /// its start, as a stop asked: the lots in flight taken back, the calls held answered. A
    /// host that drives the conductor is told the end of the run instead. 0: never.
    #[reflect(range(0..=RUN_STOP_MOST), unit = "ticks")]
    #[setting(default = 0, machine = none,
              origin = "reasoning: a loop runs until it is told to stop; a count is asked by a bench or a capture, never by a game",
              sources = "session", writer = author,
              takes_effect = next_boundary)]
    pub stop_after_ticks: u64,
    /// The loop stops this many milliseconds after the run started, as a stop asked; a host
    /// that drives the conductor is told the end of the run instead. 0: never.
    #[reflect(range(0..=RUN_STOP_MOST), unit = "ms")]
    #[setting(default = 0, machine = none,
              origin = "reasoning: a loop runs until it is told to stop; a duration is asked by a bench or a capture, never by a game",
              sources = "session", writer = author,
              takes_effect = next_boundary)]
    pub stop_after_ms: u64,
}

/// Setting bound (frame.history.image_rate_ceiling_hz): the most images a second the history of
/// a stage is reserved for, and so the fastest cadence of a stage, which bounds
/// `frame.output.rate_hz` too.
pub const IMAGE_RATE_MOST_HZ: u32 = 4_000;

/// Setting bound (frame.fingerprint.every_ticks): the longest interval between two fingerprints
/// of a track.
pub const FINGERPRINT_EVERY_MOST: u32 = 1_000_000;

/// The settings `frame.fingerprint.*`: a fingerprint of the world of a track every n steps, kept
/// in the history of the track beside its steps and compared by a replay
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` §3.16 point 10, §9). Read by node 1 when a version is applied, used by
/// node 10 at the end of each step it falls on.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.fingerprint_settings", version = 1, default)]
#[settings(domain = "frame.fingerprint", group = none)]
pub struct FrameFingerprintSettings {
    /// The steps between two fingerprints of the world of a track, taken at the end of the
    /// steps whose number it divides (`layout`: every entity, its generation and its values).
    /// 0: none, and no ring is reserved for them.
    #[reflect(range(0..=FINGERPRINT_EVERY_MOST), unit = "ticks")]
    #[setting(default = by_host(development = 120, shipped = 0), machine = none,
              origin = "reasoning: one fingerprint a second at 120 steps in development, to see a replay diverge; none in a game shipped",
              scope = track, sources = "project, session", writer = author,
              takes_effect = next_boundary)]
    pub every_ticks: u32,
}

/// Setting bound (frame.history.read_limit_max): the longest read, the most of
/// `frame.history.read_limit` too.
pub const HISTORY_READ_MOST: u32 = 1_000_000;

/// `frame.history.read_limit` stays at or below `frame.history.read_limit_max`.
fn history_settings_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    CombinationError::unless_at_most(
        set,
        (
            FrameHistorySettings::READ_LIMIT.field,
            FrameHistorySettings::READ_LIMIT_MAX.field,
        ),
        CombinationError {
            settings: &[
                FrameHistorySettings::READ_LIMIT_NAME,
                FrameHistorySettings::READ_LIMIT_MAX_NAME,
            ],
            reason: "a read without a limit gives no more than the most a read gives",
        },
    )
}

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, HostProfile};
    use t3dd_settings::{DeclaredKey, SettingsBuilder};

    use super::super::conductor::CONDUCTOR_SETS;
    use super::super::{FrameFamilyBudgets, PUBLISH_SETS};
    use super::{
        FAMILY_KEYS, SETS_TO_RUN, SETTING_SETS, declare_sets_to_run, declare_sets_to_show,
    };

    /// The published list holds each set once, among them every set the conductor reads,
    /// every set the publication reads and the budgets of the families, and the inscription to
    /// show them inscribes it whole, and nothing else, once the host has declared its families,
    /// here none.
    #[test]
    fn sets_to_show_are_all_declared() {
        // A host with no family: the keys of the budgets, declared empty.
        let families: &[DeclaredKey] = &[];
        assert_eq!(
            FrameFamilyBudgets::BUDGET_PERMILLE
                .decl()
                .and_then(|setting| setting.keys),
            Some(FAMILY_KEYS),
            "the budget of a family is a setting per key of FAMILY_KEYS"
        );
        for (rank, set) in SETTING_SETS.iter().enumerate() {
            let twice = SETTING_SETS
                .iter()
                .skip(rank + 1)
                .any(|other| other.type_name == set.type_name);
            assert!(!twice, "{} is listed once", set.type_name);
        }
        for (set, reader) in CONDUCTOR_SETS
            .iter()
            .map(|set| (set, "the conductor"))
            .chain(PUBLISH_SETS.iter().map(|set| (set, "the publication")))
            .chain([(&FrameFamilyBudgets::DECL, "the boundary of a step")])
        {
            assert!(
                SETTING_SETS
                    .iter()
                    .any(|listed| listed.type_name == set.type_name),
                "{}, which {reader} reads, is listed",
                set.type_name
            );
        }
        let frozen = |show: bool| {
            let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
            builder.declare_keys(FAMILY_KEYS, families);
            if show && let Err(error) = declare_sets_to_show(&mut builder) {
                panic!("the sets frame.* are taken: {error}");
            }
            match builder.freeze() {
                Ok((registry, _)) => registry,
                Err(error) => panic!("the registry of settings freezes: {error}"),
            }
        };
        let registry = frozen(true);
        for set in SETTING_SETS {
            assert!(
                registry.current(set, None).is_some(),
                "{} inscribed",
                set.type_name
            );
        }
        // Beside what a registry declares by itself, the settings of the list, no other: a
        // setting per key once per key the host declared, none here.
        let listed: usize = SETTING_SETS
            .iter()
            .flat_map(|set| set.settings)
            .map(|setting| match setting.keys {
                Some(keys) => {
                    assert_eq!(keys, FAMILY_KEYS, "{} has its keys", setting.name);
                    families.len()
                }
                None => 1,
            })
            .sum();
        assert_eq!(
            registry.decl_index().len(),
            frozen(false).decl_index().len() + listed,
            "nothing inscribed beyond the list"
        );
    }

    /// The sets a host that runs a conductor inscribes are among those shown, each once, in the
    /// same order, the publication's among them; the inscription takes them whole and nothing
    /// else.
    #[test]
    fn sets_to_run_are_among_sets_to_show() {
        let place = |set: &t3dd_settings::SettingSetDecl| {
            SETTING_SETS
                .iter()
                .position(|listed| listed.type_name == set.type_name)
        };
        let places: Vec<Option<usize>> = SETS_TO_RUN.iter().map(|set| place(set)).collect();
        assert!(
            places.iter().all(Option::is_some),
            "every set to run is a set to show"
        );
        assert!(
            places.windows(2).all(|pair| pair[0] < pair[1]),
            "each once, in the order of the sets to show"
        );
        for set in CONDUCTOR_SETS
            .iter()
            .chain(&[FrameFamilyBudgets::DECL])
            .chain(PUBLISH_SETS)
        {
            assert!(
                place(set).is_some()
                    && SETS_TO_RUN
                        .iter()
                        .any(|listed| listed.type_name == set.type_name),
                "{} is run",
                set.type_name
            );
        }
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        builder.declare_keys(FAMILY_KEYS, &[]);
        let before = builder.decl_index().len();
        if let Err((set, error)) = declare_sets_to_run(&mut builder) {
            panic!("the sets to run are taken: {}: {error}", set.type_name);
        }
        let listed: usize = SETS_TO_RUN
            .iter()
            .flat_map(|set| set.settings)
            .filter(|setting| setting.keys.is_none())
            .count();
        assert_eq!(
            builder.decl_index().len(),
            before + listed,
            "nothing beyond the list"
        );
    }
}
