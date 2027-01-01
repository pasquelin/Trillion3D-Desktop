//! The settings the publication of the steps, the interpolation and the cadence of the images
//! read (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9): those of an output stage have a value per stage (scope
//! `output`: a write without an address holds for every stage, `name@output:<stage>` for one),
//! read from the copies of the stage at the start of each of its images, the boundary of a
//! stage; the distance of a cut is the track's; `frame.publish.threads` and
//! `frame.publish.reserve_ticks` are read by the publication, at its next step, and
//! `frame.publish.peak_release_*` by the conductor, as a window of its watch opens.

use t3dd_base::Rate;
use t3dd_reflect::Reflect;
use t3dd_settings::{
    CombinationError, CpuLevel, FactView, PublishedCopies, SettingSetValue, SettingValue, Settings,
    fact_names,
};
use t3dd_tasks::TaskSettings;

use super::conductor::{MAX_BACKLOG_TICKS_MOST, rate_between};
use super::history::IMAGE_RATE_MOST_HZ;
use crate::cadence::CadenceLock;
use crate::interp::InterpolationMode;

/// The settings `frame.interpolation.*` an output stage reads.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.interpolation_settings", version = 1, default)]
#[settings(domain = "frame.interpolation", group = none)]
pub struct FrameInterpolationSettings {
    /// How an image places what moves: `auto` follows any display, by the case of its cadence
    /// and of the steps.
    #[setting(default = InterpolationMode::Auto, machine = none,
              origin = "reasoning: follows any display; the rule reads the cadence of the display while it runs",
              scope = output, sources = "project, user, session", writer = player)]
    pub mode: InterpolationMode,

    /// The steps the delay of display is measured over.
    #[reflect(range(16..=65536), unit = "ticks")]
    #[setting(default = 256, machine = none,
              origin = "to_measure: bench/frame-pipeline; 2.1 s at 120 steps a second",
              scope = output, sources = "project", writer = author,
              takes_effect = reload(resource("delay_window"), reason = "the ring of the delays is reserved for it at the next image of the stage"))]
    pub delay_window_ticks: u32,

    /// The centile of the delays measured that the delay of display takes, in thousandths.
    #[reflect(range(500..=1000), unit = "count(thousandths)")]
    #[setting(default = 990, machine = none,
              origin = "to_measure: bench/frame-pipeline; the 99th centile leaves at most one publication in a hundred after the delay, and the margin brings the images starved under one in a thousand",
              scope = output, sources = "project", writer = author)]
    pub delay_quantile_permille: u32,

    /// The most the delay moves per image: a step divided by this.
    #[reflect(range(1..=4096), unit = "none")]
    #[setting(default = 64, machine = none,
              origin = "to_measure: bench/frame-pipeline (no jump of the instant shown); a whole step in 64 images, half a second at 120 images a second, too slow to be seen",
              scope = output, sources = "project", writer = author)]
    pub delay_slew_fraction: u32,

    /// What an image starved adds to the delay: a step divided by this.
    #[reflect(range(1..=1024), unit = "none")]
    #[setting(default = 16, machine = none,
              origin = "to_measure: bench/frame-pipeline; an image starved raises the delay by a whole margin, the fraction of delay_margin_fraction",
              scope = output, sources = "project", writer = author)]
    pub starved_raise_fraction: u32,

    /// The most steps an extrapolation goes past the last state published; past them the
    /// image keeps the state extrapolated.
    #[reflect(range(0..=16), unit = "ticks")]
    #[setting(default = 1, machine = none,
              origin = "reasoning: the error of a straight extrapolation grows with its horizon; past one step the image keeps the state extrapolated rather than inventing further",
              scope = output, sources = "project", writer = author)]
    pub extrapolate_max_ticks: u32,

    /// The margin added to the centile of the delays: a step divided by this.
    #[reflect(range(1..=1024), unit = "none")]
    #[setting(default = 16, machine = none,
              origin = "to_measure: bench/frame-pipeline; 0.52 ms at 120 steps a second, the delay itself being measured while it runs",
              scope = output, sources = "project, platform", writer = author)]
    pub delay_margin_fraction: u32,

    /// The distance past which a move is taken for a jump and not slid: 0 cuts only on a jump
    /// marked.
    #[reflect(range(0.0..=1_000_000.0), unit = "m")]
    #[setting(default = 0.0, machine = none,
              origin = "reasoning: only the jump marked cuts",
              scope = track, sources = "project", writer = author)]
    pub snap_distance_m: f64,
}

/// The settings `frame.cadence.*`: the lock of the phase of the steps on the images.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.cadence_settings", version = 1, default)]
#[settings(domain = "frame.cadence", group = none)]
pub struct FrameCadenceSettings {
    /// Whether the phase of the steps locks on the images when the cadences agree.
    #[setting(default = CadenceLock::Auto, machine = none,
              origin = "reasoning: locked when the cadences agree",
              scope = output, sources = "project, user", writer = player)]
    pub lock: CadenceLock,

    /// How far two cadences may be apart and still agree, in millionths.
    #[reflect(range(0..=50_000), unit = "count(millionths)")]
    #[setting(default = 2000, machine = none,
              origin = "reasoning: covers a display at 119.88 Hz against 120 steps a second, and one at 59.94 Hz against two steps an image (1 000 millionths)",
              scope = output, sources = "project", writer = author)]
    pub lock_tolerance_ppm: u32,
}

/// Setting bound (frame.output.rate_hz): the fewest images per second of a stage, one.
pub const OUTPUT_RATE_LOWEST: Rate = Rate::whole(1);

/// The settings `frame.output.rate_*` of a stage: its cadence, a value per stage (scope `output`),
/// read by the stage in the copies of its scope at the start of each of its images
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.output_rate_settings", version = 1, default)]
#[settings(domain = "frame.output", group = none, check = output_rate_valid)]
pub struct FrameOutputRateSettings {
    /// The images per second of the stage: a whole number or an exact fraction (`60`,
    /// `30000/1001`), from 1 to the highest bound of `frame.history.image_rate_ceiling_hz`.
    /// Empty (`{}` in a file, `null` in JSON): no output, the stage draws no image of its own
    /// cadence. Past `frame.history.image_rate_ceiling_hz`, the history of the images of the stage
    /// only reaches back a little less.
    #[reflect(unit = "Hz")]
    #[setting(default = None, machine = none,
              origin = "reasoning: a host without a window has no output; in P2 the cadence comes from the display",
              scope = output, sources = "project, session", writer = author,
              takes_effect = next_boundary)]
    pub rate_hz: Option<Rate>,
}

impl FrameOutputRateSettings {
    /// The cadence `copies`, the copies of the scope of a stage, hold: the value of their copy of
    /// this set, the declared default when they hold none. What a stage reads when it is added.
    pub fn rate_in(copies: &PublishedCopies) -> Option<Rate> {
        copies
            .get(Self::DECL)
            .map_or(Self::RATE_HZ_DEFAULT, |copy| {
                rate_of(&copy.read(Self::RATE_HZ.field))
            })
    }

    /// The cadence `copies` hold, when the buffers applied at the start of the image changed it:
    /// `None` when nothing changed, so that an image where nothing changed reads nothing. What a
    /// stage reads at each image, after `ImageInput::apply_settings`.
    pub fn rate_changed(copies: &PublishedCopies) -> Option<Option<Rate>> {
        let moved = copies
            .changed(Self::DECL)
            .is_some_and(|bits| bits.contains(Self::RATE_HZ.field));
        moved.then(|| Self::rate_in(copies))
    }
}

/// The cadence `value` holds: a rate, or none for the empty value.
#[inline]
fn rate_of(value: &SettingValue) -> Option<Rate> {
    match value {
        SettingValue::Rate(rate) => Some(*rate),
        _ => None,
    }
}

/// The settings a cadence outside its bounds puts in cause.
const OUTPUT_RATE_IN_CAUSE: &[&str] = &[FrameOutputRateSettings::RATE_HZ_NAME];

/// The check of the set `frame.output.rate_*`: a cadence written lies within its bounds, which a
/// `Rate` holds in the check of its set.
fn output_rate_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    match set.read(FrameOutputRateSettings::RATE_HZ.field) {
        SettingValue::Rate(rate) if !output_rate_within_bounds(rate) => Err(CombinationError {
            settings: OUTPUT_RATE_IN_CAUSE,
            reason: t3dd_base::joined_text!(
                "the images per second of a stage lie outside the bounds `setting.describe ",
                FrameOutputRateSettings::RATE_HZ_NAME,
                "` gives"
            ),
        }),
        _ => Ok(()),
    }
}

/// Whether `rate` lies within `OUTPUT_RATE_LOWEST` and the highest bound of
/// `frame.history.image_rate_ceiling_hz`, by exact products.
fn output_rate_within_bounds(rate: Rate) -> bool {
    rate_between(rate, OUTPUT_RATE_LOWEST, Rate::whole(IMAGE_RATE_MOST_HZ))
}

/// The settings `frame.publish.*`: the publication of the steps.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.publish_settings", version = 1, default)]
#[settings(domain = "frame.publish", group = none)]
pub struct FramePublishSettings {
    /// The threads the publication of a step runs on: the fewest of the frame workers and of
    /// the threads past which the copies of the processor stop gaining
    /// (`memory.copy_saturation_threads`, measured in the background); until that is
    /// measured, the units of the fastest level of cores the process may use, bounded by the
    /// frame workers.
    #[reflect(range(1..=PUBLISH_THREADS_MOST), unit = "count(threads)")]
    #[setting(default = derived(publish_threads_rule, reads = [TaskSettings::FRAME_WORKERS_NAME, COPY_SATURATION_FACT, fact_names::CPU_LEVELS]),
              origin = "measure: bench/resultats/P1/prep-frame-attente.json, part D, on the machine of measure only (5 to 7 threads, a collapse at 11 and 12); the other platforms to measure",
              sources = "platform, session", writer = author)]
    pub threads: u32,

    /// The steps of lanes the publication keeps made ahead, past the one step a slot started
    /// again keeps: what a slot that holds more steps than it ever did (a backlog, steps added
    /// to a slot published and not yet taken) takes instead of making a lane in the step. They are
    /// kept once per backlog the slots of the track may hold at once: one without a stage, two
    /// when every stage shows every step, one per slot when a stage may skip. Each step kept
    /// ahead holds one record of 64 bytes per entity a step publishes, at the most a step
    /// published. Empty (`{}` in a file, `null` in JSON): the rule `auto`, the steps a
    /// slot holds at most less one (`frame.pipeline.max_pending_ticks`), so that no backlog
    /// allocates; a project whose worlds publish many entities lowers it, a backlog deeper than
    /// it then making its lanes in the step.
    #[reflect(range(0..=MAX_BACKLOG_TICKS_MOST), unit = "ticks")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule auto, every step a slot may hold made ahead, so that a backlog never allocates in a step (criterion C-2)",
              sources = "project, user", writer = author)]
    pub reserve_ticks: Option<u32>,

    /// How long the steps must publish well less than what their track keeps memory for, before a
    /// lot of service gives that memory back, off the steps: opening a scene publishes its whole
    /// world in one step, and almost nothing moves after. The steps are watched by windows of this
    /// length: the memory goes back one window after the peak at the soonest, two at the latest, and
    /// a load that comes back within a window keeps it. The steps that come back later to the peak
    /// take the memory again, once. Read as a window opens, as the two below. Empty (`{}` in a file, `null` in JSON): never given back by
    /// itself.
    #[reflect(range(100..=3_600_000), unit = "ms")]
    #[setting(default = Some(10_000), machine = none,
              origin = "reasoning: the delay after which jemalloc gives unused pages back by default (dirty_decay_ms, 10 s); longer than a fight or a camera cut that comes back, shorter than the work that follows the opening of a scene",
              sources = "project, user", writer = author)]
    pub peak_release_ms: Option<u32>,

    /// How far below the memory kept the steps of a window must stay for it to be given back: the
    /// most of it they may need, in thousandths. The gap with the whole is what keeps a load near
    /// the limit from giving back and taking again.
    #[reflect(range(0..=1000), unit = "count(thousandths)")]
    #[setting(default = 250, machine = none,
              origin = "reasoning: given back under a quarter, as a growing table that also shrinks; the room kept is the power of two above the need, and the load must pass that power, not double, before anything is made again",
              sources = "project, user", writer = author)]
    pub peak_release_permille: u32,

    /// The fewest bytes worth a lot of service, and the wake of a loop at rest: under it, the
    /// memory of a peak stays with its track.
    #[reflect(range(0..=1_073_741_824), unit = "bytes")]
    #[setting(default = 16_777_216, machine = none,
              origin = "reasoning: 16 MiB, what a track of some ten thousand moving entities keeps: a small world never wakes a loop at rest for it",
              sources = "project, user", writer = author)]
    pub peak_release_min_bytes: u64,
}

/// The settings `frame.publish.probe.*`: the short series of copies that measures the threads
/// past which the copies of the processor stop gaining (`memory.copy_saturation_threads`), run
/// in the background, never in a frame
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// §3.9).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.publish_probe_settings", version = 1, default)]
#[settings(domain = "frame.publish.probe", group = none)]
pub struct FramePublishProbeSettings {
    /// The bytes one round copies, every thread together: the series takes twice
    /// as much memory, which it gives back at its end.
    #[reflect(range(1_048_576..=1_073_741_824), unit = "bytes")]
    #[setting(default = 67_108_864, machine = none,
              origin = "to_measure: frame-pipeline; the case of 10⁶ records of 64 bytes of §12",
              sources = "project, user", writer = author,
              takes_effect = reload(resource("copy_saturation_probe"), reason = "the probe reads it when it runs: at start and when the topology of the machine changes"))]
    pub bytes: u64,

    /// The rounds run for each count of threads, the best throughput kept. A round cut by an
    /// image is run again, at most as many times as this.
    #[reflect(range(1..=100), unit = "count(rounds)")]
    #[setting(default = 5, machine = none,
              origin = "to_measure: frame-pipeline; the best of several rounds sets a preemption aside",
              sources = "project, user", writer = author,
              takes_effect = reload(resource("copy_saturation_probe"), reason = "the probe reads it when it runs: at start and when the topology of the machine changes"))]
    pub rounds: u32,

    /// The gain of throughput, in thousandths, under which one thread more no longer counts as
    /// a gain.
    #[reflect(range(0..=1000), unit = "count(thousandths)")]
    #[setting(default = 50, machine = none,
              origin = "to_measure: frame-pipeline; a gain of 5 % is past the noise of a series of copies",
              sources = "project, user", writer = author,
              takes_effect = reload(resource("copy_saturation_probe"), reason = "the probe reads it when it runs: at start and when the topology of the machine changes"))]
    pub min_gain_permille: u32,
}

/// Every set the publication of the steps, the interpolation and the cadence of the images
/// read, as this crate declares them: a part of `SETTING_SETS`, the list a host inscribes, read
/// by the tests that look for these sets in a host.
pub const PUBLISH_SETS: &[&t3dd_settings::SettingSetDecl] = &[
    FramePublishSettings::DECL,
    FrameInterpolationSettings::DECL,
    FrameCadenceSettings::DECL,
    FramePublishProbeSettings::DECL,
];

/// Setting bound (frame.publish.threads): the most participants of the scheduler, the bound of
/// `task.max_participants`, read from its declaration.
pub const PUBLISH_THREADS_MOST: u32 = *t3dd_tasks::TaskSettings::MAX_PARTICIPANTS_RANGE.end();

/// The fact of the threads past which the copies of the processor stop gaining: the name the
/// facts declare, never a copy of it.
pub const COPY_SATURATION_FACT: &str = fact_names::MEMORY_COPY_SATURATION_THREADS;

/// The rule of `frame.publish.threads` on what `view` reads.
fn publish_threads_rule(view: &FactView<'_>) -> SettingValue {
    let workers = view.setting_u32(TaskSettings::FRAME_WORKERS_NAME);
    let saturation = view
        .unsigned(COPY_SATURATION_FACT)
        .and_then(|threads| u32::try_from(threads).ok());
    // The fastest level in use: one whose cores the process may not use bounds nothing (an
    // affinity, a quota or a mode of energy that leaves only the slower cores).
    let fastest = view
        .levels(fact_names::CPU_LEVELS)
        .iter()
        .map(CpuLevel::units_in_use)
        .find(|&units| units > 0);
    SettingValue::Unsigned(u64::from(publish_threads(workers, saturation, fastest)))
}

/// The threads of the publication: the fewest of the frame workers `workers` and of the
/// threads `saturation` past which the copies stop gaining, when measured; otherwise the units
/// `fastest` of the fastest level of cores, bounded by the frame workers. Never all the workers
/// by principle; at least one, within the bounds of the setting. A fact or a setting absent is
/// not a bound.
pub fn publish_threads(workers: Option<u32>, saturation: Option<u32>, fastest: Option<u32>) -> u32 {
    let bound = saturation.or(fastest);
    let threads = match (workers, bound) {
        (Some(workers), Some(bound)) => workers.min(bound),
        (Some(one), None) | (None, Some(one)) => one,
        (None, None) => *FramePublishSettings::THREADS_RANGE.start(),
    };
    threads.clamp(
        *FramePublishSettings::THREADS_RANGE.start(),
        PUBLISH_THREADS_MOST,
    )
}
