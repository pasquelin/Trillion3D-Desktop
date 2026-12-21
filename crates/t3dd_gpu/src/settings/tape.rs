//! The settings of the command tapes: the size of a chunk and how many the reservoir of a
//! device holds, the worst image it holds without a refusal, the floor of a block of encoding,
//! the bytes a pass pushes to its shaders and the tapes kept from one image to the next. Each
//! default and each bound is written once, here; `TapeOptions::sizes` is the one place that
//! applies them, at the opening.

use core::num::NonZeroU32;
use core::ops::RangeInclusive;
use core::sync::atomic::Ordering;

use t3dd_base::{BuildSetting, NS_PER_US, build_setting};
use t3dd_frame::settings::{FrameServiceSettings, FrameSimSettings};
use t3dd_journal::journal;
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::fact_names::{CPU_LEVELS, MEMORY_ALLOWED_BYTES, MEMORY_PAGE_BYTES};
use t3dd_settings::{FactSet, FactView, SettingRef, SettingSetValue, SettingValue, Settings};
use t3dd_tasks::TaskSettings;

use crate::device::GpuDevice;
use crate::model::error::{GpuError, codes};
use crate::module::GPU_CHANNEL;
use crate::settings::memory::{GpuFlightSettings, PERMILLE, within};
use crate::settings::surface::{GpuSurfaceSettings, WINDOW_MAX, surface_max_rule};
use crate::tape::format::TYPICAL_COMMAND_WORDS;

/// Carries a change of `gpu.encode.min_block_words` to the open `device`: at the service point
/// of the module, once per change, never per image; the plan of the next image reads it.
pub(crate) fn carry_tape_setting(device: &GpuDevice, values: &dyn SettingSetValue) {
    if let Some(encode) = value_as::<GpuEncodeSettings>(values) {
        // Relaxed: a value of a setting, read alone by the plan; it orders nothing.
        device
            .image
            .min_block_words
            .store(encode.min_block_words, Ordering::Relaxed);
    }
}

/// Fixed (format): the bytes of one word of a tape.
pub(crate) const WORD_BYTES: u32 = u32::BITS / u8::BITS;

/// Setting bound (gpu.tape.chunk_bytes): the smallest chunk, 4 KiB.
pub(crate) const CHUNK_BYTES_LOWEST: u32 = 4 << 10;
/// Setting bound (gpu.tape.chunk_bytes): the largest chunk, 4 MiB.
pub(crate) const CHUNK_BYTES_HIGHEST: u32 = 4 << 20;
/// Setting bound (gpu.tape.chunk_l2_permille): no share at all is refused.
pub(crate) const CHUNK_PERMILLE_LOWEST: u32 = 1;
/// Setting bound (gpu.tape.chunk_l2_permille): the whole cache.
pub(crate) const CHUNK_PERMILLE_HIGHEST: u32 = 1_000;
/// Setting bound (gpu.tape.chunks): the fewest chunks of the reservoir.
pub(crate) const CHUNKS_LOWEST: u32 = 16;
/// Setting bound (gpu.tape.chunks): the most chunks of the reservoir.
pub(crate) const CHUNKS_HIGHEST: u32 = 1_048_576;
/// Setting bound (gpu.tape.commands_per_image): the fewest commands an image holds.
pub(crate) const COMMANDS_LOWEST: u32 = 1_024;
/// Setting bound (gpu.tape.commands_per_image): the most.
pub(crate) const COMMANDS_HIGHEST: u32 = 16_777_216;
/// Setting bound (gpu.tape.tapes_per_image): the fewest tapes of the worst image.
pub(crate) const TAPES_LOWEST: u32 = 16;
/// Setting bound (gpu.tape.tapes_per_image): the most.
pub(crate) const TAPES_HIGHEST: u32 = 65_536;
/// Setting bound (gpu.tape.max_growth_factor): no growth.
pub(crate) const GROWTH_LOWEST: u32 = 1;
/// Setting bound (gpu.tape.max_growth_factor): the most times the reservoir grows.
pub(crate) const GROWTH_HIGHEST: u32 = 64;
/// Setting bound (gpu.encode.min_block_words): no floor.
pub(crate) const MIN_BLOCK_LOWEST: u32 = 0;
/// Setting bound (gpu.encode.min_block_words): the most words of a floor.
pub(crate) const MIN_BLOCK_HIGHEST: u32 = 16_777_216;
/// Setting bound (gpu.kept.max_tapes): no tape kept.
pub(crate) const KEPT_TAPES_LOWEST: u32 = 0;
/// Setting bound (gpu.kept.max_tapes): the most tapes kept.
pub(crate) const KEPT_TAPES_HIGHEST: u32 = 65_536;
/// Setting bound (gpu.kept.service_budget_us): a microsecond, one form per service point.
pub(crate) const KEPT_SERVICE_BUDGET_US_LOWEST: u32 = 1;
/// Setting bound (gpu.kept.service_budget_us): a second.
pub(crate) const KEPT_SERVICE_BUDGET_US_HIGHEST: u32 = 1_000_000;
/// Setting bound (gpu.kept.residence_retry_max_points): asked again at each service point.
pub(crate) const RESIDENCE_RETRY_POINTS_LOWEST: u32 = 1;
/// Setting bound (gpu.kept.residence_retry_max_points): the most service points between two tries.
pub(crate) const RESIDENCE_RETRY_POINTS_HIGHEST: u32 = 65_536;
/// Setting default (gpu.kept.service_budget_us): the period of one step at the rate of a new
/// game, 120 steps a second, rounded down, taken by the rule while no set declares
/// `frame.sim.rate_hz`: the rule reads that setting once it is declared.
pub const STEP_US_UNTIL_RATE: u32 = 8_333;
/// Fixed (structure): the kept forms take at most a half of a lot of service of the main track,
/// the rule of `gpu.kept.service_budget_us` (§9): this divides the lot.
const KEPT_SHARE_OF_SERVICE: u128 = 2;
/// Setting bound (gpu.pools.spare): one spare reserve a family at least.
pub(crate) const POOL_SPARE_LOWEST: u32 = 1;
/// Setting bound (gpu.pools.spare): the most spare reserves of a family.
pub(crate) const POOL_SPARE_HIGHEST: u32 = 65_536;
/// Setting bound (gpu.pools.background): one background reserve a family at least.
pub(crate) const POOL_BACKGROUND_LOWEST: u32 = 1;
/// Setting bound (gpu.pools.background): the most background reserves of a family.
pub(crate) const POOL_BACKGROUND_HIGHEST: u32 = 65_536;
/// Setting bound (gpu.pools.max_growth_factor): no growth.
pub(crate) const POOL_GROWTH_LOWEST: u32 = 1;
/// Setting bound (gpu.pools.max_growth_factor): the most times a reservoir grows.
pub(crate) const POOL_GROWTH_HIGHEST: u32 = 64;
/// Setting bound (gpu.pools.image_cases): `reasoning:` one case, the caller alone.
pub(crate) const IMAGE_CASES_LOWEST: u32 = 1;
/// Setting bound (gpu.pools.image_cases): `reasoning:` the highest bound of
/// `task.max_participants`, past which no worker encodes.
pub(crate) const IMAGE_CASES_HIGHEST: u32 = 4_096;
/// Setting bound (gpu.pools.max_per_queue): one batch a submission at least.
pub(crate) const PER_QUEUE_LOWEST: u32 = 1;
/// Setting bound (gpu.pools.max_per_queue): the most reserves a queue holds alive.
pub(crate) const PER_QUEUE_HIGHEST: u32 = 1_048_576;
/// Setting bound (gpu.push_data_bytes): `standard:` the least push constants Vulkan
/// guarantees.
pub(crate) const PUSH_DATA_LOWEST: u64 = 128;
/// The upper bound of `gpu.push_data_bytes`, written once with the boundaries
/// (`t3dd_gpu_words`).
pub use t3dd_gpu_words::PUSH_DATA_HIGHEST;

/// Setting bound (gpu.tape.reservoir_memory_permille): `reasoning:` a thousandth of the memory
/// allowed.
pub(crate) const RESERVOIR_PERMILLE_LOWEST: u32 = 1;
/// Setting bound (gpu.tape.reservoir_memory_permille): `reasoning:` the whole memory allowed.
pub(crate) const RESERVOIR_PERMILLE_HIGHEST: u32 = 1_000;
/// Setting bound (gpu.tape.reservoir_max_bytes): `reasoning:` 16 chunks of 4 KiB, the smallest
/// reservoir the lower bounds give.
pub(crate) const RESERVOIR_BYTES_LOWEST: u64 = 64 << 10;
/// Setting bound (gpu.tape.reservoir_max_bytes): `reasoning:` the product of the upper bounds of
/// `gpu.tape.chunks`, `gpu.tape.chunk_bytes` and `gpu.tape.max_growth_factor`, which bounds
/// nothing more.
pub(crate) const RESERVOIR_BYTES_HIGHEST: u64 = 1 << 48;

/// `count` brought within `range`.
pub(crate) fn count_within(count: u64, range: RangeInclusive<u32>) -> u32 {
    u32::try_from(count)
        .unwrap_or(*range.end())
        .clamp(*range.start(), *range.end())
}

/// The largest power of two at most `value`; 0 for 0: a size rounded down to a power of two.
pub(crate) fn power_of_two_at_most(value: u64) -> u64 {
    value.checked_ilog2().map_or(0, |power| 1_u64 << power)
}

/// W, the bytes of the worst image: `commands` commands of `TYPICAL_COMMAND_WORDS` words.
fn worst_image_bytes(commands: u32) -> u64 {
    u64::from(commands).saturating_mul(u64::from(TYPICAL_COMMAND_WORDS * WORD_BYTES))
}

/// The ceiling of a chunk: the share `permille` of the cache of one core of the fastest level
/// of cores in use, its second level (`l2_bytes ÷ cores_per_l2`), else its first level of data,
/// else the page of the memory; `None` with nothing read.
fn cache_ceiling(view: &FactView<'_>) -> Option<u64> {
    let permille = view.setting_u32_or(
        GpuTapeSettings::CHUNK_L2_PERMILLE_NAME,
        GpuTapeSettings::CHUNK_L2_PERMILLE_DEFAULT,
    );
    ceiling_of(view, permille)
}

/// The ceiling of a chunk on the facts `view` reads, at `permille` of the cache of a core.
fn ceiling_of(view: &FactView<'_>, permille: u32) -> Option<u64> {
    let level = view
        .levels(CPU_LEVELS)
        .iter()
        .find(|level| level.units_in_use() > 0);
    let l2_share = level.and_then(|level| {
        level
            .l2_bytes
            .checked_div(u64::from(level.cores_per_l2))
            .filter(|bytes| *bytes > 0)
    });
    let l1d = level
        .map(|level| level.l1d_bytes)
        .filter(|bytes| *bytes > 0);
    let cache = l2_share
        .or(l1d)
        .or_else(|| view.unsigned(MEMORY_PAGE_BYTES))?;
    Some(cache.saturating_mul(u64::from(permille)) / PERMILLE)
}

/// `gpu.tape.chunk_bytes` under `ceiling`: the smaller of the ceiling and W ÷ `tapes` (the
/// average tape of the worst image), rounded down to a power of two, within the bounds, so
/// that the end of each tape loses at most one chunk and those ends sum to at most W; with no
/// ceiling read, the lowest bound.
pub(crate) fn chunk_bytes_of(ceiling: Option<u64>, commands: u32, tapes: u32) -> u32 {
    let Some(ceiling) = ceiling else {
        return CHUNK_BYTES_LOWEST;
    };
    let average = worst_image_bytes(commands) / u64::from(tapes.max(1));
    let share = ceiling.min(average);
    count_within(
        power_of_two_at_most(share),
        CHUNK_BYTES_LOWEST..=CHUNK_BYTES_HIGHEST,
    )
}

/// `gpu.tape.chunk_bytes` on the facts and the settings the view reads: `chunk_bytes_of` under
/// the ceiling of the cache.
pub(crate) fn chunk_bytes_rule(view: &FactView<'_>) -> u32 {
    chunk_bytes_of(
        cache_ceiling(view),
        view.setting_u32_or(
            GpuTapeSettings::COMMANDS_PER_IMAGE_NAME,
            GpuTapeSettings::COMMANDS_PER_IMAGE_DEFAULT,
        ),
        view.setting_u32_or(
            GpuTapeSettings::TAPES_PER_IMAGE_NAME,
            GpuTapeSettings::TAPES_PER_IMAGE_DEFAULT,
        ),
    )
}

/// `gpu.tape.chunk_bytes` as a default derived from the facts.
fn chunk_bytes_setting_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(u64::from(chunk_bytes_rule(view)))
}

/// The worst image the reservoir of chunks holds without a refusal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct WorstImage {
    /// Its commands, `gpu.tape.commands_per_image`.
    pub(crate) commands: u32,
    /// Its tapes, `gpu.tape.tapes_per_image`.
    pub(crate) tapes: u32,
    /// The images in flight, `gpu.images_in_flight_capacity`.
    pub(crate) images: u32,
}

/// `gpu.tape.chunks`: per image in flight, the worst image cut in chunks of `chunk_bytes`
/// (⌈W ÷ chunk⌉) plus one chunk per tape (the end each tape leaves partly empty), then one
/// chunk per tape kept, within the bounds.
pub(crate) fn chunks_rule(worst: WorstImage, chunk_bytes: u32, kept_tapes: u32) -> u32 {
    let per_image = worst_image_bytes(worst.commands)
        .div_ceil(u64::from(chunk_bytes.max(1)))
        .saturating_add(u64::from(worst.tapes));
    let chunks = per_image
        .saturating_mul(u64::from(worst.images))
        .saturating_add(u64::from(kept_tapes));
    count_within(chunks, CHUNKS_LOWEST..=CHUNKS_HIGHEST)
}

/// The rule of `gpu.tape.chunks` brought under the ceiling `max_bytes`: at most
/// ⌊`max_bytes` ÷ `chunk_bytes`⌋ chunks, within the bounds.
pub(crate) fn chunks_under(chunks: u32, chunk_bytes: u32, max_bytes: u64) -> u32 {
    let most = max_bytes / u64::from(chunk_bytes.max(1));
    count_within(u64::from(chunks).min(most), CHUNKS_LOWEST..=CHUNKS_HIGHEST)
}

/// R, the bytes of the reservoir the rules give at the chunk of the rule `chunk_rule`: the
/// worst image and the tapes kept, whatever `gpu.tape.chunk_bytes` is set to.
pub(crate) fn reservoir_rule_bytes(worst: WorstImage, chunk_rule: u32, kept_tapes: u32) -> u64 {
    u64::from(chunks_rule(worst, chunk_rule, kept_tapes)).saturating_mul(u64::from(chunk_rule))
}

/// `gpu.tape.reservoir_max_bytes`: the larger of the share `permille` of `allowed`, the memory
/// allowed to the process, and R × `growth`, so that the worst image and its growth always fit;
/// without the fact, its upper bound; within the bounds.
pub(crate) fn reservoir_max_of(
    allowed: Option<u64>,
    permille: u32,
    rule_bytes: u64,
    growth: u32,
) -> u64 {
    let share = allowed.map_or(RESERVOIR_BYTES_HIGHEST, |allowed| {
        let share = u128::from(allowed) * u128::from(permille) / u128::from(PERMILLE);
        u64::try_from(share).unwrap_or(u64::MAX)
    });
    share
        .max(rule_bytes.saturating_mul(u64::from(growth)))
        .clamp(RESERVOIR_BYTES_LOWEST, RESERVOIR_BYTES_HIGHEST)
}

/// The worst image the view reads.
fn worst_of(view: &FactView<'_>) -> WorstImage {
    WorstImage {
        commands: view.setting_u32_or(
            GpuTapeSettings::COMMANDS_PER_IMAGE_NAME,
            GpuTapeSettings::COMMANDS_PER_IMAGE_DEFAULT,
        ),
        tapes: view.setting_u32_or(
            GpuTapeSettings::TAPES_PER_IMAGE_NAME,
            GpuTapeSettings::TAPES_PER_IMAGE_DEFAULT,
        ),
        images: view.setting_u32_or(
            GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_NAME,
            GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_DEFAULT,
        ),
    }
}

/// `gpu.tape.reservoir_max_bytes` on the facts and the settings the view reads.
fn reservoir_max_rule(view: &FactView<'_>) -> u64 {
    let rule_bytes = reservoir_rule_bytes(
        worst_of(view),
        chunk_bytes_rule(view),
        view.setting_u32_or(
            GpuKeptSettings::MAX_TAPES_NAME,
            GpuKeptSettings::MAX_TAPES_DEFAULT,
        ),
    );
    reservoir_max_of(
        view.unsigned(MEMORY_ALLOWED_BYTES),
        view.setting_u32_or(
            GpuTapeSettings::RESERVOIR_MEMORY_PERMILLE_NAME,
            GpuTapeSettings::RESERVOIR_MEMORY_PERMILLE_DEFAULT,
        ),
        rule_bytes,
        view.setting_u32_or(
            GpuTapeSettings::MAX_GROWTH_FACTOR_NAME,
            GpuTapeSettings::MAX_GROWTH_FACTOR_DEFAULT,
        ),
    )
}

/// `gpu.tape.reservoir_max_bytes` as a default derived from the facts and the settings.
fn reservoir_max_setting_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(reservoir_max_rule(view))
}

/// `gpu.tape.chunks` as a default derived from the settings it reads; the size of a chunk is
/// the one set, else the one of its own rule; brought under `gpu.tape.reservoir_max_bytes`,
/// the one set, else the one of its rule.
fn chunks_setting_rule(view: &FactView<'_>) -> SettingValue {
    let chunk_bytes = view
        .setting_u32(GpuTapeSettings::CHUNK_BYTES_NAME)
        .unwrap_or_else(|| chunk_bytes_rule(view));
    let max_bytes = view
        .setting_unsigned(GpuTapeSettings::RESERVOIR_MAX_BYTES_NAME)
        .unwrap_or_else(|| reservoir_max_rule(view));
    let chunks = chunks_rule(
        worst_of(view),
        chunk_bytes,
        view.setting_u32_or(
            GpuKeptSettings::MAX_TAPES_NAME,
            GpuKeptSettings::MAX_TAPES_DEFAULT,
        ),
    );
    SettingValue::Unsigned(u64::from(chunks_under(chunks, chunk_bytes, max_bytes)))
}

/// What the preparation checks of the reservoir on `facts` and the values set, before anything
/// is made: R past the memory allowed is refused; the rule of `gpu.tape.chunks` brought under
/// the ceiling, when the count in force is the one it gives, is said in the journal, once, with
/// what lowered it: a chunk set by hand above its rule, or a ceiling below the reservoir of the
/// rules. The line says what the rule gives, so it stays true of the same count set by hand.
/// `images` is `gpu.images_in_flight_capacity`.
///
/// # Errors
///
/// `gpu.setting_out_of_range` naming `gpu.tape.commands_per_image` when the worst image does
/// not fit the memory allowed to the process.
pub(crate) fn check_reservoir(
    facts: &FactSet,
    options: &TapeOptions,
    images: u32,
) -> Result<(), GpuError> {
    let tape = &options.tape;
    let view = FactView::of_facts(
        facts,
        &[CPU_LEVELS, MEMORY_PAGE_BYTES, MEMORY_ALLOWED_BYTES],
    );
    let worst = WorstImage {
        commands: tape.commands_per_image,
        tapes: tape.tapes_per_image,
        images,
    };
    let kept = options.kept.max_tapes;
    let chunk_rule = chunk_bytes_of(
        ceiling_of(&view, tape.chunk_l2_permille),
        tape.commands_per_image,
        tape.tapes_per_image,
    );
    let rule_bytes = reservoir_rule_bytes(worst, chunk_rule, kept);
    if let Some(allowed) = view.unsigned(MEMORY_ALLOWED_BYTES)
        && rule_bytes > allowed
    {
        return Err(GpuError::WorstImagePastMemory {
            bytes: rule_bytes,
            allowed,
        });
    }
    let wanted = chunks_rule(worst, tape.chunk_bytes, kept);
    let kept_to = chunks_under(wanted, tape.chunk_bytes, tape.reservoir_max_bytes);
    // Said only for the value in force: a count of chunks set by hand is judged by `sizes`.
    if kept_to >= wanted || tape.chunks != kept_to {
        return Ok(());
    }
    if tape.chunk_bytes > chunk_rule {
        journal!(
            warn,
            GPU_CHANNEL,
            t3dd_base::joined_text!(
                "the rule of ",
                GpuTapeSettings::CHUNKS_NAME,
                " gives {} chunks rather than {}: ",
                GpuTapeSettings::CHUNK_BYTES_NAME,
                " is set to {} by hand, above its rule ({}), and the reservoir stays under ",
                GpuTapeSettings::RESERVOIR_MAX_BYTES_NAME,
                " ({} bytes); the worst image may be refused (",
                codes::TAPE_FULL.as_str(),
                "): lower ",
                GpuTapeSettings::CHUNK_BYTES_NAME,
                " or raise ",
                GpuTapeSettings::RESERVOIR_MEMORY_PERMILLE_NAME
            ),
            kept_to,
            wanted,
            tape.chunk_bytes,
            chunk_rule,
            tape.reservoir_max_bytes
        );
    } else {
        journal!(
            warn,
            GPU_CHANNEL,
            t3dd_base::joined_text!(
                "the rule of ",
                GpuTapeSettings::CHUNKS_NAME,
                " gives {} chunks rather than {}: ",
                GpuTapeSettings::RESERVOIR_MAX_BYTES_NAME,
                " ({} bytes) is below the reservoir of the rules ({} bytes); the worst image may be refused (",
                codes::TAPE_FULL.as_str(),
                "): raise ",
                GpuTapeSettings::RESERVOIR_MAX_BYTES_NAME
            ),
            kept_to,
            wanted,
            tape.reservoir_max_bytes,
            rule_bytes
        );
    }
    Ok(())
}

/// The settings `gpu.tape.*`: the chunks the tapes are written in.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.tape_settings", version = 1, default)]
#[settings(domain = "gpu.tape", group = none)]
pub struct GpuTapeSettings {
    /// The size of a chunk of a tape: the smaller of a ceiling and the average tape of the
    /// worst image (its bytes ÷ `gpu.tape.tapes_per_image`), rounded down to a power of two.
    /// The ceiling is the share `gpu.tape.chunk_l2_permille` of the second-level cache of one
    /// core of the fastest level in use; where the platform does not give that cache, its
    /// first-level data cache, and failing both the memory page, never a size assumed.
    #[reflect(range(CHUNK_BYTES_LOWEST..=CHUNK_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = derived(chunk_bytes_setting_rule,
                                reads = [CPU_LEVELS, MEMORY_PAGE_BYTES, GpuTapeSettings::CHUNK_L2_PERMILLE_NAME,
                                         GpuTapeSettings::COMMANDS_PER_IMAGE_NAME, GpuTapeSettings::TAPES_PER_IMAGE_NAME]),
              origin = "fact: cpu.levels, memory.page_bytes; the average tape of the worst image",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the reservoir of chunks is reserved at the opening"))]
    pub chunk_bytes: u32,

    /// The share of the second-level cache of a core a chunk takes, in thousandths: while it
    /// encodes, a worker reads a chunk, writes the native commands and reads the table of
    /// handles; a quarter of its cache goes to the chunk.
    #[reflect(range(CHUNK_PERMILLE_LOWEST..=CHUNK_PERMILLE_HIGHEST), unit = "count(permille)")]
    #[setting(default = 250, machine = none,
              origin = "to_measure: bench/gpu-enregistrement; a quarter of the cache of a core goes to the chunk being read",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the reservoir of chunks is reserved at the opening"))]
    pub chunk_l2_permille: u32,

    /// The chunks of the reservoir: per image in flight, the worst image of
    /// `gpu.tape.commands_per_image` commands cut in chunks, plus one chunk per tape of
    /// `gpu.tape.tapes_per_image` (the end each leaves partly empty); then one chunk per tape
    /// kept; brought at most to ⌊`gpu.tape.reservoir_max_bytes` ÷ `gpu.tape.chunk_bytes`⌋, a
    /// value above refused at the preparation. Empty of a chunk, a recorder refuses its whole
    /// pass (`gpu.tape_full`), and the reservoir grows at the next service point, up to
    /// `gpu.tape.max_growth_factor` times.
    #[reflect(range(CHUNKS_LOWEST..=CHUNKS_HIGHEST), unit = "count(chunks)")]
    #[setting(default = derived(chunks_setting_rule,
                                reads = [CPU_LEVELS, MEMORY_PAGE_BYTES, GpuTapeSettings::CHUNK_L2_PERMILLE_NAME,
                                         GpuTapeSettings::CHUNK_BYTES_NAME, GpuTapeSettings::COMMANDS_PER_IMAGE_NAME,
                                         GpuTapeSettings::TAPES_PER_IMAGE_NAME,
                                         GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_NAME, GpuKeptSettings::MAX_TAPES_NAME,
                                         GpuTapeSettings::RESERVOIR_MAX_BYTES_NAME, MEMORY_ALLOWED_BYTES,
                                         GpuTapeSettings::RESERVOIR_MEMORY_PERMILLE_NAME,
                                         GpuTapeSettings::MAX_GROWTH_FACTOR_NAME]),
              origin = "reasoning: the worst image the reservoir holds without a refusal, cut in chunks, plus the end of each of its tapes, plus the tapes kept",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the reservoir of chunks is reserved at the opening"))]
    pub chunks: u32,

    /// The commands of the worst image held without a refusal: the chain of fallbacks of the
    /// driving by the GPU, which may end in a loop of indirect draws, the interface and the
    /// debug draws of an editor. A typical image counts hundreds.
    #[reflect(range(COMMANDS_LOWEST..=COMMANDS_HIGHEST), unit = "count(commands)")]
    #[setting(default = 65_536, machine = none,
              origin = "to_measure: P3, bench/rendu-1m-instances",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the reservoir of chunks is reserved at the opening"))]
    pub commands_per_image: u32,

    /// The tapes of the worst image held without a refusal: the passes of a whole image graph
    /// count in hundreds. Each tape leaves its last chunk partly empty.
    #[reflect(range(TAPES_LOWEST..=TAPES_HIGHEST), unit = "count(tapes)")]
    #[setting(default = 512, machine = none,
              origin = "to_measure: P3, bench/rendu-1m-instances; the passes of a whole image graph count in hundreds",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the reservoir of chunks is reserved at the opening"))]
    pub tapes_per_image: u32,

    /// The most times the reservoir of chunks grows, at a service point after a refusal, by
    /// segments of `gpu.tape.chunks` chunks set once: a reservoir that had to grow fourfold no
    /// longer answers a peak, the rule of `gpu.tape.commands_per_image` or of
    /// `gpu.tape.tapes_per_image` is to raise; past it, the refusal stays said. 1: no growth.
    /// The growth stops too under `gpu.tape.reservoir_max_bytes`, which never goes under the
    /// reservoir of the rules times this factor.
    #[reflect(range(GROWTH_LOWEST..=GROWTH_HIGHEST), unit = "count(times)")]
    #[setting(default = 4, machine = none,
              origin = "to_measure: P3, bench/rendu-1m-instances; a reservoir that had to grow fourfold no longer answers a peak",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the queue of the free chunks and the places of the segments are reserved at the opening"))]
    pub max_growth_factor: u32,

    /// The share of the memory allowed to the process the reservoir of chunks takes at most, in
    /// thousandths: the tapes never take the place of the world on a small machine, when a
    /// chunk or a count of chunks set by hand would ask it. The ceiling never goes under the
    /// reservoir of the rules and its growth, so this eighth never bites with the defaults.
    #[reflect(range(RESERVOIR_PERMILLE_LOWEST..=RESERVOIR_PERMILLE_HIGHEST), unit = "count(permille)")]
    #[setting(default = 125, machine = none,
              origin = "to_measure: P3, bench/rendu-1m-instances; an eighth, the share the history takes already",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the reservoir of chunks is reserved at the opening"))]
    pub reservoir_memory_permille: u32,

    /// The ceiling of the reservoir of chunks, its growth included: the larger of
    /// `memory.allowed_bytes` × `gpu.tape.reservoir_memory_permille` ÷ 1 000 and of the
    /// reservoir of the rules (at the chunk of its rule) × `gpu.tape.max_growth_factor`. The
    /// rule of `gpu.tape.chunks` is brought under it; a reservoir set above it is refused at the
    /// preparation; the growth stops under it.
    #[reflect(range(RESERVOIR_BYTES_LOWEST..=RESERVOIR_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = derived(reservoir_max_setting_rule,
                                reads = [MEMORY_ALLOWED_BYTES, GpuTapeSettings::RESERVOIR_MEMORY_PERMILLE_NAME,
                                         GpuTapeSettings::MAX_GROWTH_FACTOR_NAME, CPU_LEVELS, MEMORY_PAGE_BYTES,
                                         GpuTapeSettings::CHUNK_L2_PERMILLE_NAME, GpuTapeSettings::COMMANDS_PER_IMAGE_NAME,
                                         GpuTapeSettings::TAPES_PER_IMAGE_NAME, GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_NAME,
                                         GpuKeptSettings::MAX_TAPES_NAME]),
              origin = "fact: memory.allowed_bytes; never under the reservoir of the rules and its growth",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the reservoir of chunks is reserved at the opening"))]
    pub reservoir_max_bytes: u64,
}

/// The setting `gpu.encode.min_block_words`.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.encode_settings", version = 1, default)]
#[settings(domain = "gpu.encode", group = none)]
pub struct GpuEncodeSettings {
    /// The fewest words of a block of encoding: 0, no floor, the blocks following the even
    /// share between the workers alone, until `bench/gpu-enregistrement` measured, per API, the
    /// fixed cost of a native command buffer against the cost of a word.
    #[reflect(range(MIN_BLOCK_LOWEST..=MIN_BLOCK_HIGHEST), unit = "count(words)")]
    #[setting(default = 0, machine = none,
              origin = "to_measure: bench/gpu-enregistrement, the words whose encoding costs as much as one native command buffer",
              sources = "project, platform, user, session", writer = author)]
    pub min_block_words: u32,
}

/// The settings `gpu.kept.*`: the tapes kept and the making of their native forms.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.kept_settings", version = 1, default)]
#[settings(domain = "gpu.kept", group = none)]
pub struct GpuKeptSettings {
    /// The tapes kept from one image to the next; past it, a tape is encoded again at each
    /// image.
    #[reflect(range(KEPT_TAPES_LOWEST..=KEPT_TAPES_HIGHEST), unit = "count(tapes)")]
    #[setting(default = 512, machine = none,
              origin = "to_measure: P3, bench/scene-immobile-gpu; the passes of a whole image graph count in hundreds",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the reservoir of chunks holds one chunk per tape kept"))]
    pub max_tapes: u32,

    /// The time a service point of the module takes, at most, to make the native forms of the
    /// kept tapes asked: past it, the forms left wait for the next service point; one form at
    /// least per service point.
    #[reflect(range(KEPT_SERVICE_BUDGET_US_LOWEST..=KEPT_SERVICE_BUDGET_US_HIGHEST), unit = "us")]
    #[setting(default = derived(kept_service_budget_rule,
                                reads = [FrameSimSettings::RATE_HZ_NAME, FrameServiceSettings::BUDGET_FRACTION_NAME]),
              origin = "reasoning: the kept forms take at most half the time the steps of the main track wait for a lot of service; to_measure: P3, bench/scene-immobile-gpu",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "read once by the device at its opening"))]
    pub service_budget_us: u32,

    /// The most service points a kept form refused for want of residence waits before it is
    /// asked again: the wait doubles at each refusal in a row, up to this.
    #[reflect(range(RESIDENCE_RETRY_POINTS_LOWEST..=RESIDENCE_RETRY_POINTS_HIGHEST), unit = "count(points)")]
    #[setting(default = 64, machine = none,
              origin = "to_measure: P3, bench/scene-immobile-gpu; the passes encoded again while their form waits for residence",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "read once by the device at its opening"))]
    pub residence_retry_max_points: u32,
}

/// `gpu.kept.service_budget_us`: half the budget of a lot of service of the main track, the
/// period of a step divided by `frame.service.budget_fraction`, then by two, within the bounds.
/// While no set declares `frame.sim.rate_hz`, the step of a new game; while the view does not
/// read the fraction, its default.
fn kept_service_budget_rule(view: &FactView<'_>) -> SettingValue {
    let step_ns = match view.setting(FrameSimSettings::RATE_HZ_NAME) {
        Some(SettingValue::Rate(rate)) => rate.instant_ns(1),
        _ => u128::from(STEP_US_UNTIL_RATE) * u128::from(NS_PER_US),
    };
    let fraction = view.setting_u32_or(
        FrameServiceSettings::BUDGET_FRACTION_NAME,
        FrameServiceSettings::default().budget_fraction,
    );
    SettingValue::Unsigned(u64::from(kept_service_budget(step_ns, fraction)))
}

/// The rule of `gpu.kept.service_budget_us` on the period of a step, in nanoseconds, and the
/// fraction of a lot of service.
pub(crate) fn kept_service_budget(step_ns: u128, fraction: u32) -> u32 {
    let budget_us =
        step_ns / u128::from(NS_PER_US) / u128::from(fraction.max(1)) / KEPT_SHARE_OF_SERVICE;
    u32::try_from(budget_us)
        .unwrap_or(KEPT_SERVICE_BUDGET_US_HIGHEST)
        .clamp(
            KEPT_SERVICE_BUDGET_US_LOWEST,
            KEPT_SERVICE_BUDGET_US_HIGHEST,
        )
}

/// The participants that may play a part of the encoding: the frame workers `frame` and the
/// service workers `service` (an absent count is 0). The one writing of this sum, which the
/// rules of `gpu.pools.spare` and of `gpu.pools.image_cases` read, each within its own bounds.
fn participants_of(frame: Option<u32>, service: Option<u32>) -> u64 {
    u64::from(frame.unwrap_or(0)).saturating_add(u64::from(service.unwrap_or(0)))
}

/// `gpu.pools.spare`: one spare reserve per participant (`participants_of`); with none, the
/// caller alone, 1.
pub(crate) fn pool_spare_of(frame: Option<u32>, service: Option<u32>) -> u32 {
    count_within(
        participants_of(frame, service),
        POOL_SPARE_LOWEST..=POOL_SPARE_HIGHEST,
    )
}

/// `gpu.pools.background`: one background batch per service worker `service` and per image of
/// delay `images`; no service worker, or none read, the lowest bound.
pub(crate) fn pool_background_of(service: Option<u32>, images: u32) -> u32 {
    let batches = service.map_or(0, |service| {
        u64::from(service).saturating_mul(u64::from(images))
    });
    count_within(batches, POOL_BACKGROUND_LOWEST..=POOL_BACKGROUND_HIGHEST)
}

/// The reserves of a reservoir of a family of queues: its spare and background ones,
/// (`spare` + `background`) × `growth`, and those its surfaces bring, `surfaces` × `images`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FamilyReserves {
    /// `gpu.pools.spare`.
    pub(crate) spare: u32,
    /// `gpu.pools.background`.
    pub(crate) background: u32,
    /// `gpu.pools.max_growth_factor`.
    pub(crate) growth: u32,
    /// `gpu.surface.max`.
    pub(crate) surfaces: u32,
    /// `gpu.images_in_flight_capacity`: the reserves each surface brings.
    pub(crate) images: u32,
}

impl FamilyReserves {
    /// The places a queue keeps beside the reserves of the parts: the bounds of the two
    /// reservoirs, (`spare` + `background`) × `growth`, plus the reserves of the surfaces,
    /// `surfaces` × `images`. The one writing of these terms, which the rule of
    /// `gpu.pools.max_per_queue` and its inverse read.
    fn beside_parts(self) -> u64 {
        u64::from(self.spare)
            .saturating_add(u64::from(self.background))
            .saturating_mul(u64::from(self.growth))
            .saturating_add(self.of_surfaces())
    }

    /// The places the reserves of the surfaces take: `surfaces` × `images`.
    fn of_surfaces(self) -> u64 {
        u64::from(self.surfaces).saturating_mul(u64::from(self.images))
    }

    /// The places the reserves of `parts` parts take: one per part and per image in flight.
    fn of_parts(self, parts: u32) -> u64 {
        u64::from(parts).saturating_mul(u64::from(self.images))
    }
}

/// `gpu.pools.max_per_queue`: one reserve per participant and per image in flight, the reserve
/// of a part for the image i taken back at the image i + `images`, plus the bounds of the two
/// reservoirs of the family, (`spare` + `background`) × `growth`, plus the reserves of the
/// surfaces, `surfaces` × `images`, within the bounds.
pub(crate) fn pool_max_per_queue_of(participants: u32, family: FamilyReserves) -> u32 {
    let reserves = family
        .of_parts(participants)
        .saturating_add(family.beside_parts());
    count_within(reserves, PER_QUEUE_LOWEST..=PER_QUEUE_HIGHEST)
}

/// The bound of the cases of image, B: the parts whose reserves of image have their places in
/// `max_per_queue`, the inverse of the rule of `gpu.pools.max_per_queue`, ⌊(`max_per_queue` −
/// (`spare` + `background`) × `growth` − `surfaces` × `images`) ÷ `images`⌋, saturating, at
/// most the highest bound of `gpu.pools.image_cases`. At the rule, the participants it was
/// given; set lower by hand, fewer parts, never less growth of the reservoirs.
pub(crate) fn image_case_bound_of(max_per_queue: u32, family: FamilyReserves) -> u32 {
    let left = u64::from(max_per_queue).saturating_sub(family.beside_parts());
    let parts = left.checked_div(u64::from(family.images)).unwrap_or(0);
    count_within(parts, 0..=IMAGE_CASES_HIGHEST)
}

/// `gpu.pools.image_cases` on the settings the view reads: the participants the rule of
/// `gpu.pools.spare` reads, the frame workers applied and the service workers that help the
/// frame, within its own bounds.
fn pool_image_cases_rule(view: &FactView<'_>) -> u32 {
    let participants = participants_of(
        view.setting_u32(TaskSettings::FRAME_WORKERS_NAME),
        view.setting_u32(TaskSettings::SERVICE_WORKERS_NAME),
    );
    count_within(participants, IMAGE_CASES_LOWEST..=IMAGE_CASES_HIGHEST)
}

/// `gpu.pools.image_cases` as a default derived from the settings it reads.
fn pool_image_cases_setting_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(u64::from(pool_image_cases_rule(view)))
}

/// `gpu.pools.spare` on the settings the view reads.
fn pool_spare_rule(view: &FactView<'_>) -> u32 {
    pool_spare_of(
        view.setting_u32(TaskSettings::FRAME_WORKERS_NAME),
        view.setting_u32(TaskSettings::SERVICE_WORKERS_NAME),
    )
}

/// `gpu.pools.background` on the settings the view reads; the images in flight absent, their
/// declared default.
fn pool_background_rule(view: &FactView<'_>) -> u32 {
    pool_background_of(
        view.setting_u32(TaskSettings::SERVICE_WORKERS_NAME),
        view.setting_u32_or(
            GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_NAME,
            GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_DEFAULT,
        ),
    )
}

/// `gpu.pools.max_per_queue` on the settings the view reads: an absent `task.max_participants`
/// takes the lowest bound of its declaration; an absent `gpu.pools.*`, its own rule on the
/// same view, or its default for the growth; an absent `gpu.surface.max`, its own rule.
fn pool_max_per_queue_rule(view: &FactView<'_>) -> u32 {
    pool_max_per_queue_of(
        view.setting_u32_or(
            TaskSettings::MAX_PARTICIPANTS_NAME,
            *TaskSettings::MAX_PARTICIPANTS_RANGE.start(),
        ),
        FamilyReserves {
            spare: view
                .setting_u32(GpuPoolSettings::SPARE_NAME)
                .unwrap_or_else(|| pool_spare_rule(view)),
            background: view
                .setting_u32(GpuPoolSettings::BACKGROUND_NAME)
                .unwrap_or_else(|| pool_background_rule(view)),
            growth: view.setting_u32_or(
                GpuPoolSettings::MAX_GROWTH_FACTOR_NAME,
                GpuPoolSettings::MAX_GROWTH_FACTOR_DEFAULT,
            ),
            surfaces: view
                .setting_u32(GpuSurfaceSettings::MAX_NAME)
                .unwrap_or_else(|| surface_max_rule(view)),
            images: view.setting_u32_or(
                GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_NAME,
                GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_DEFAULT,
            ),
        },
    )
}

/// `gpu.pools.spare` as a default derived from the settings it reads.
fn pool_spare_setting_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(u64::from(pool_spare_rule(view)))
}

/// `gpu.pools.background` as a default derived from the settings it reads.
fn pool_background_setting_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(u64::from(pool_background_rule(view)))
}

/// `gpu.pools.max_per_queue` as a default derived from the settings it reads.
fn pool_max_per_queue_setting_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(u64::from(pool_max_per_queue_rule(view)))
}

/// The settings `gpu.pools.*`: the reservoirs of native reserves of each family of queues,
/// and the most reserves a queue holds alive.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.pool_settings", version = 1, default)]
#[settings(domain = "gpu.pools", group = none)]
pub struct GpuPoolSettings {
    /// The background reserves of a family of queues: one background batch per service worker
    /// and per image of delay, `task.service_workers` × `gpu.images_in_flight_capacity`. A
    /// reserve serves only its family, so each family has its reservoir, of this size.
    #[reflect(range(POOL_BACKGROUND_LOWEST..=POOL_BACKGROUND_HIGHEST), unit = "count(reserves)")]
    #[setting(default = derived(pool_background_setting_rule,
                                reads = [TaskSettings::SERVICE_WORKERS_NAME, GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_NAME]),
              machine = none,
              origin = "reasoning: one background batch per service worker and per image of delay",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the reservoirs are reserved at the opening"))]
    pub background: u32,

    /// The spare reserves of a family of queues: one per worker whose reserve is still busy,
    /// `task.frame_workers` + `task.service_workers` (the service workers that help the frame
    /// play parts of the encoding too); at least 1, the caller alone.
    #[reflect(range(POOL_SPARE_LOWEST..=POOL_SPARE_HIGHEST), unit = "count(reserves)")]
    #[setting(default = derived(pool_spare_setting_rule,
                                reads = [TaskSettings::FRAME_WORKERS_NAME, TaskSettings::SERVICE_WORKERS_NAME]),
              machine = none,
              origin = "reasoning: one spare reserve per worker whose reserve is still busy",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the reservoirs are reserved at the opening"))]
    pub spare: u32,

    /// The most times a reservoir of reserves grows: a reservoir that had to grow fourfold no
    /// longer answers a peak but a card that no longer moves on; past it, the growth stops
    /// and the refusal stays said.
    #[reflect(range(POOL_GROWTH_LOWEST..=POOL_GROWTH_HIGHEST), unit = "count(times)")]
    #[setting(default = 4, machine = none,
              origin = "reasoning: a reservoir that had to grow fourfold no longer answers a peak but a card that no longer moves on",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the queue of each reservoir is reserved at its creation at this bound, and a full queue would lose a reserve"))]
    pub max_growth_factor: u32,

    /// The most reserves a queue holds alive, so the most batches one submission carries:
    /// `gpu.images_in_flight_capacity` × `task.max_participants` (a reserve of each part for
    /// each image in flight) + (`gpu.pools.spare` + `gpu.pools.background`) ×
    /// `gpu.pools.max_growth_factor` + `gpu.surface.max` × `gpu.images_in_flight_capacity`
    /// (the reserves of presentation each surface brings to the main family). A value under
    /// the places of the two reservoirs, of the surfaces and of `gpu.pools.image_cases` parts,
    /// (`spare` + `background`) × `growth` + `gpu.surface.max` ×
    /// `gpu.images_in_flight_capacity` + `gpu.images_in_flight_capacity` ×
    /// `gpu.pools.image_cases`, refuses the preparation of the module; a value under the rule
    /// but at or above that floor narrows first the bound of the cases of image, B, the parts
    /// whose reserves of image have their places, which `gpu.status` names (`case_bound`).
    #[reflect(range(PER_QUEUE_LOWEST..=PER_QUEUE_HIGHEST), unit = "count(reserves)")]
    #[setting(default = derived(pool_max_per_queue_setting_rule,
                                reads = [TaskSettings::MAX_PARTICIPANTS_NAME, GpuPoolSettings::SPARE_NAME, GpuPoolSettings::BACKGROUND_NAME,
                                         GpuPoolSettings::MAX_GROWTH_FACTOR_NAME, TaskSettings::FRAME_WORKERS_NAME,
                                         TaskSettings::SERVICE_WORKERS_NAME, GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_NAME,
                                         GpuSurfaceSettings::MAX_NAME, WINDOW_MAX]),
              machine = none,
              origin = "reasoning: one reserve per participant and per image in flight, the reserve of a part for the image i taken back at the image i + gpu.images_in_flight_capacity, plus the bounds of the two reservoirs of the family, plus the reserves of presentation each surface brings",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the array of each queue is reserved at the opening and never grows"))]
    pub max_per_queue: u32,

    /// The cases of reserves of image a realization makes at the opening, per native queue and
    /// per region of image: one per participant that encodes, the frame workers applied and
    /// the service workers that help the frame. Not `task.max_participants`, the bound of the
    /// life of the process, which would make reserves for workers that never encode; the cases
    /// a growth of the workers asks are made at the next service point, an image at most
    /// encoded more in series.
    #[reflect(range(IMAGE_CASES_LOWEST..=IMAGE_CASES_HIGHEST), unit = "count(cases)")]
    #[setting(default = derived(pool_image_cases_setting_rule,
                                reads = [TaskSettings::FRAME_WORKERS_NAME, TaskSettings::SERVICE_WORKERS_NAME]),
              machine = none,
              origin = "reasoning: one case per participant that encodes, at the opening; the bound of the life of the process would make reserves for workers that never encode, and the cases a growth asks are made at the next service point",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the cases are made at the opening"))]
    pub image_cases: u32,
}

/// The counts of the reservoirs of reserves of a device, each checked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PoolCounts {
    /// `gpu.pools.spare`.
    pub spare: NonZeroU32,
    /// `gpu.pools.background`.
    pub background: NonZeroU32,
    /// `gpu.pools.max_growth_factor`.
    pub max_growth_factor: NonZeroU32,
    /// `gpu.pools.max_per_queue`.
    pub max_per_queue: NonZeroU32,
}

/// `value`, checked within its range, as a count that is never zero.
fn nonzero_within(
    setting: SettingRef,
    range: RangeInclusive<u32>,
    value: u32,
) -> Result<NonZeroU32, GpuError> {
    let value = within(setting, range.clone(), value)?;
    NonZeroU32::new(value).ok_or(GpuError::SettingOutOfRange {
        key: setting.name(),
        value: 0,
        lowest: u64::from(*range.start()),
        highest: u64::from(*range.end()),
    })
}

/// Setting default (gpu.push_data_bytes): `standard:` the least push constants Vulkan
/// guarantees.
pub const PUSH_DATA_DEFAULT: u64 = 128;

/// The build setting `gpu.push_data_bytes`, read once, at compile time.
const PUSH_DATA_SETTING: BuildSetting = build_setting!(
    "gpu.push_data_bytes",
    "T3DD_GPU_PUSH_DATA_BYTES",
    PUSH_DATA_DEFAULT,
    PUSH_DATA_LOWEST,
    PUSH_DATA_HIGHEST
);

/// The bytes a pass pushes to its shaders in one block, as this build was compiled.
pub const PUSH_DATA_BYTES: u32 = PUSH_DATA_SETTING.value_u32();

/// The setting `gpu.push_data_bytes`.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.push_settings", version = 1, default)]
#[settings(domain = "gpu", group = none)]
pub struct GpuPushSettings {
    /// The bytes a pass pushes to its shaders in one block: `PUSH_DATA_BYTES`, compiled in.
    #[reflect(range(PUSH_DATA_LOWEST..=PUSH_DATA_HIGHEST), unit = "bytes")]
    #[setting(default = PUSH_DATA_DEFAULT, machine = none,
              origin = "standard: the least push constants Vulkan guarantees",
              writer = author,
              takes_effect = build(value = PUSH_DATA_SETTING.value(),
                                   reason = "the form of the shaders depends on it"))]
    pub push_data_bytes: u64,
}

/// What the tapes of a device open with: the values of their settings, taken once by the
/// module.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TapeOptions {
    /// `gpu.tape.*`.
    pub tape: GpuTapeSettings,
    /// `gpu.encode.min_block_words`.
    pub encode: GpuEncodeSettings,
    /// `gpu.kept.max_tapes`.
    pub kept: GpuKeptSettings,
    /// `gpu.pools.*`.
    pub pools: GpuPoolSettings,
}

/// The sizes the tapes of a device open with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TapeSizes {
    /// The words of a chunk, its link word included.
    pub chunk_words: u32,
    /// The chunks of the reservoir at the opening: those of a segment.
    pub chunks: u32,
    /// The most segments the reservoir holds, the one of the opening included.
    pub growth_factor: u32,
    /// The words of the largest block of pushed data.
    pub push_words: u32,
}

impl TapeOptions {
    /// The sizes these options give, each value checked against its range, then the reservoir
    /// against its ceiling, before anything is allocated: the growth stops at the earlier of
    /// `gpu.tape.max_growth_factor` segments and of the most segments under
    /// `gpu.tape.reservoir_max_bytes`, at least one.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration: only a
    /// code that fills these options by hand, without the registry, can give one; and naming
    /// `gpu.tape.chunks` when `gpu.tape.chunks` × `gpu.tape.chunk_bytes` passes
    /// `gpu.tape.reservoir_max_bytes`.
    pub fn sizes(&self) -> Result<TapeSizes, GpuError> {
        let chunk_bytes = within(
            GpuTapeSettings::CHUNK_BYTES,
            GpuTapeSettings::CHUNK_BYTES_RANGE,
            self.tape.chunk_bytes,
        )?;
        let chunks = within(
            GpuTapeSettings::CHUNKS,
            GpuTapeSettings::CHUNKS_RANGE,
            self.tape.chunks,
        )?;
        let growth_factor = within(
            GpuTapeSettings::MAX_GROWTH_FACTOR,
            GpuTapeSettings::MAX_GROWTH_FACTOR_RANGE,
            self.tape.max_growth_factor,
        )?;
        let ceiling = within(
            GpuTapeSettings::RESERVOIR_MAX_BYTES,
            GpuTapeSettings::RESERVOIR_MAX_BYTES_RANGE,
            self.tape.reservoir_max_bytes,
        )?;
        let segment = u64::from(chunks) * u64::from(chunk_bytes);
        if segment > ceiling {
            return Err(GpuError::ReservoirPastItsCeiling {
                bytes: segment,
                ceiling,
            });
        }
        let under = t3dd_base::saturated_u32_of(ceiling / segment.max(1));
        Ok(TapeSizes {
            chunk_words: chunk_bytes / WORD_BYTES,
            chunks,
            growth_factor: growth_factor.min(under.max(1)),
            push_words: PUSH_DATA_BYTES.div_ceil(WORD_BYTES),
        })
    }

    /// The most reserves a queue holds alive, `gpu.pools.max_per_queue`, checked against its
    /// range only: what a realization without reservoirs reads at its opening.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration.
    pub fn max_per_queue(&self) -> Result<NonZeroU32, GpuError> {
        nonzero_within(
            GpuPoolSettings::MAX_PER_QUEUE,
            GpuPoolSettings::MAX_PER_QUEUE_RANGE,
            self.pools.max_per_queue,
        )
    }

    /// The cases of reserves of image made at the opening per native queue and per region of
    /// image, `gpu.pools.image_cases`, checked against its range: what a realization with
    /// reserves of image reads at the opening.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration.
    pub fn image_cases(&self) -> Result<NonZeroU32, GpuError> {
        nonzero_within(
            GpuPoolSettings::IMAGE_CASES,
            GpuPoolSettings::IMAGE_CASES_RANGE,
            self.pools.image_cases,
        )
    }

    /// The background reservoir of a family at its largest, `gpu.pools.background` ×
    /// `gpu.pools.max_growth_factor`, each checked against its range only: what a realization
    /// that bounds its background reserves without growing them holds, before the reserves its
    /// surfaces bring.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration.
    #[cfg(any(test, feature = "reference-backend"))]
    pub(crate) fn background_reserves(&self) -> Result<NonZeroU32, GpuError> {
        let (background, growth) = self.background_and_growth()?;
        Ok(background.saturating_mul(growth))
    }

    /// `gpu.pools.background` and `gpu.pools.max_growth_factor`, each checked against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration.
    fn background_and_growth(&self) -> Result<(NonZeroU32, NonZeroU32), GpuError> {
        let background = nonzero_within(
            GpuPoolSettings::BACKGROUND,
            GpuPoolSettings::BACKGROUND_RANGE,
            self.pools.background,
        )?;
        let growth = nonzero_within(
            GpuPoolSettings::MAX_GROWTH_FACTOR,
            GpuPoolSettings::MAX_GROWTH_FACTOR_RANGE,
            self.pools.max_growth_factor,
        )?;
        Ok((background, growth))
    }

    /// The tapes kept, `gpu.kept.max_tapes`, checked against its range: the forms a device
    /// holds and puts in retreat, reserved at its opening.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration.
    pub fn kept_tapes(&self) -> Result<u32, GpuError> {
        within(
            GpuKeptSettings::MAX_TAPES,
            GpuKeptSettings::MAX_TAPES_RANGE,
            self.kept.max_tapes,
        )
    }

    /// The time a service point takes to make kept forms, `gpu.kept.service_budget_us`,
    /// checked against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration.
    pub fn kept_service_budget_us(&self) -> Result<u32, GpuError> {
        within(
            GpuKeptSettings::SERVICE_BUDGET_US,
            GpuKeptSettings::SERVICE_BUDGET_US_RANGE,
            self.kept.service_budget_us,
        )
    }

    /// The most service points between two tries of a form refused for want of residence,
    /// `gpu.kept.residence_retry_max_points`, checked against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration.
    pub fn kept_residence_retry_max_points(&self) -> Result<u32, GpuError> {
        within(
            GpuKeptSettings::RESIDENCE_RETRY_MAX_POINTS,
            GpuKeptSettings::RESIDENCE_RETRY_MAX_POINTS_RANGE,
            self.kept.residence_retry_max_points,
        )
    }

    /// The counts of the reservoirs of reserves, each checked against its range, then
    /// `gpu.pools.max_per_queue` against the starting sizes of the two reservoirs of a family,
    /// `spare` + `background`: what a realization with reservoirs reads (the preparation of the
    /// module and every opening check more, `DeviceOptions::image_case_bound`).
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value outside its range, or for a
    /// `gpu.pools.max_per_queue` under `spare` + `background`, that sum said as its lowest.
    pub fn pool_counts(&self) -> Result<PoolCounts, GpuError> {
        let spare = nonzero_within(
            GpuPoolSettings::SPARE,
            GpuPoolSettings::SPARE_RANGE,
            self.pools.spare,
        )?;
        let (background, max_growth_factor) = self.background_and_growth()?;
        let max_per_queue = self.max_per_queue()?;
        let starting = u64::from(spare.get()) + u64::from(background.get());
        if u64::from(max_per_queue.get()) < starting {
            return Err(GpuError::SettingOutOfRange {
                key: GpuPoolSettings::MAX_PER_QUEUE.name(),
                value: u64::from(max_per_queue.get()),
                lowest: starting,
                highest: u64::from(*GpuPoolSettings::MAX_PER_QUEUE_RANGE.end()),
            });
        }
        Ok(PoolCounts {
            spare,
            background,
            max_growth_factor,
            max_per_queue,
        })
    }

    /// The bound of the cases of image, B (`image_case_bound_of`), on a device of `images`
    /// images in flight and at most `surfaces` surfaces, both checked against their ranges:
    /// what `DeviceOptions::image_case_bound` gives. B is `gpu.pools.image_cases` at least.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value outside its range; for a
    /// `gpu.pools.max_per_queue` under the places of `gpu.pools.image_cases` parts beside the
    /// reservoirs and the surfaces, that sum said as its lowest; and, when that sum passes the
    /// highest bound of `gpu.pools.max_per_queue`, naming the setting to lower,
    /// `gpu.pools.max_growth_factor`, or the larger of `gpu.pools.spare` and
    /// `gpu.pools.background` when no growth is left to take.
    pub(crate) fn case_bound_within(
        &self,
        images: u32,
        surfaces: u32,
    ) -> Result<NonZeroU32, GpuError> {
        let spare = nonzero_within(
            GpuPoolSettings::SPARE,
            GpuPoolSettings::SPARE_RANGE,
            self.pools.spare,
        )?;
        let (background, growth) = self.background_and_growth()?;
        let max_per_queue = self.max_per_queue()?;
        let image_cases = self.image_cases()?;
        let family = FamilyReserves {
            spare: spare.get(),
            background: background.get(),
            growth: growth.get(),
            surfaces,
            images,
        };
        let lowest = family
            .beside_parts()
            .saturating_add(family.of_parts(image_cases.get()));
        let highest = u64::from(PER_QUEUE_HIGHEST);
        if lowest > highest {
            return Err(places_past_the_bound(family, image_cases.get()));
        }
        if u64::from(max_per_queue.get()) < lowest {
            return Err(GpuError::SettingOutOfRange {
                key: GpuPoolSettings::MAX_PER_QUEUE.name(),
                value: u64::from(max_per_queue.get()),
                lowest,
                highest,
            });
        }
        // At least `image_cases` past the floor just checked: never zero.
        Ok(
            NonZeroU32::new(image_case_bound_of(max_per_queue.get(), family))
                .unwrap_or(image_cases),
        )
    }
}

/// The refusal of reservoirs, surfaces and `image_cases` parts whose places pass the highest
/// bound of `gpu.pools.max_per_queue`: it names the setting to lower, with the most it may
/// take beside the others; the growth first, else the larger starting size of a reservoir.
fn places_past_the_bound(family: FamilyReserves, image_cases: u32) -> GpuError {
    let room = u64::from(PER_QUEUE_HIGHEST)
        .saturating_sub(family.of_surfaces())
        .saturating_sub(family.of_parts(image_cases));
    let starting = u64::from(family.spare).saturating_add(u64::from(family.background));
    let growth_room = room.checked_div(starting).unwrap_or(0);
    if family.growth > POOL_GROWTH_LOWEST && growth_room >= u64::from(POOL_GROWTH_LOWEST) {
        return GpuError::SettingOutOfRange {
            key: GpuPoolSettings::MAX_GROWTH_FACTOR.name(),
            value: u64::from(family.growth),
            lowest: u64::from(POOL_GROWTH_LOWEST),
            highest: growth_room,
        };
    }
    let (setting, value, lowest, other) = if family.spare >= family.background {
        (
            GpuPoolSettings::SPARE,
            family.spare,
            POOL_SPARE_LOWEST,
            family.background,
        )
    } else {
        (
            GpuPoolSettings::BACKGROUND,
            family.background,
            POOL_BACKGROUND_LOWEST,
            family.spare,
        )
    };
    let per_growth = room.checked_div(u64::from(family.growth)).unwrap_or(0);
    GpuError::SettingOutOfRange {
        key: setting.name(),
        value: u64::from(value),
        lowest: u64::from(lowest),
        highest: per_growth.saturating_sub(u64::from(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use t3dd_settings::{CpuLevel, FactSet, FactValue};

    use crate::backend::DeviceOptions;
    use crate::encode::tests::{blocks_of, buffer, images, lend_ranked, words};
    use crate::retire::tests::device;

    /// The setting says the bytes the shaders were built with, whatever the default. Fault seen
    /// failing, on a build at `T3DD_GPU_PUSH_DATA_BYTES=most`: it said the default. The step
    /// `build-settings` of `tools/check.sh` plays it so; the default build compiles the default,
    /// and `a_setting_of_the_build_answers_the_value_compiled` of `t3dd_settings` proves there
    /// that a setting of the build shows its value compiled.
    #[test]
    fn the_push_setting_says_the_bytes_compiled() {
        let said = GpuPushSettings::default().push_data_bytes;
        assert_eq!(said, u64::from(PUSH_DATA_BYTES));
    }

    #[test]
    fn a_block_floor_changed_while_running_reaches_the_plan() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let (last, each) = (buffer(&device, 1), buffer(&device, 8));
        let mut images = images(&device, 4, true);
        carry_tape_setting(
            &device,
            &GpuEncodeSettings {
                min_block_words: 1 << 20,
            },
        );
        lend_ranked(&device, 8, last, each);
        images.run();
        assert!(device.take_back_image_tapes().is_some());
        assert_eq!(blocks_of(&device), [(0, 7)], "one block under the floor");
        assert_eq!(words(&device, each), [1, 2, 3, 4, 5, 6, 7, 8]);
    }

    /// A machine whose fastest level has `l2` bytes shared by `cores`, `l1d` of first level.
    fn facts(l2: u64, cores: u32, l1d: u64) -> FactSet {
        let mut facts = FactSet::new();
        let level = CpuLevel {
            name: t3dd_base::test_support::name_key("performance"),
            available: 4,
            max: 4,
            l1d_bytes: l1d,
            l2_bytes: l2,
            cores_per_l2: cores,
            threads_per_core: 0,
            available_cores: 0,
            frame_workers: 0,
        };
        facts.set(CPU_LEVELS, FactValue::Levels(Box::new([level])));
        facts
    }

    /// The ceiling of the cache on `facts`, the average tape of the worst image large enough
    /// never to be the smaller.
    fn chunk_on(facts: &FactSet) -> u32 {
        let ceiling = cache_ceiling(&FactView::of_facts(facts, &[CPU_LEVELS, MEMORY_PAGE_BYTES]));
        chunk_bytes_of(ceiling, COMMANDS_HIGHEST, TAPES_LOWEST)
    }

    #[test]
    fn the_kept_service_budget_is_half_a_lot_of_service() {
        // 120 steps a second and a quarter of a step: about 1 040 µs.
        let step_ns = u128::from(STEP_US_UNTIL_RATE) * u128::from(NS_PER_US);
        assert_eq!(kept_service_budget(step_ns, 4), 1_041);
        // A view that reads nothing takes the step of a new game and the default fraction.
        let facts = FactSet::new();
        let view = FactView::of_facts(
            &facts,
            &[
                FrameSimSettings::RATE_HZ_NAME,
                FrameServiceSettings::BUDGET_FRACTION_NAME,
            ],
        );
        assert_eq!(
            kept_service_budget_rule(&view),
            SettingValue::Unsigned(1_041)
        );
        assert_eq!(GpuKeptSettings::default().service_budget_us, 1_041);
        // Within the bounds.
        assert_eq!(kept_service_budget(0, 4), KEPT_SERVICE_BUDGET_US_LOWEST);
    }

    #[test]
    fn a_chunk_takes_a_share_of_the_cache_of_a_core() {
        // 16 MiB shared by four cores: 4 MiB a core, a quarter is 1 MiB.
        assert_eq!(chunk_on(&facts(16 << 20, 4, 128 << 10)), 1 << 20);
        // 1.5 MiB a core: a quarter, 384 KiB, rounded down to 256 KiB.
        assert_eq!(chunk_on(&facts(3 << 20, 2, 64 << 10)), 256 << 10);
        // No second level said: the first level of data.
        assert_eq!(chunk_on(&facts(0, 1, 64 << 10)), CHUNK_BYTES_LOWEST * 4);
        // No level at all: the page, within the bounds.
        let mut paged = FactSet::new();
        paged.set(MEMORY_PAGE_BYTES, FactValue::Unsigned(64 << 10));
        assert_eq!(chunk_on(&paged), 16 << 10);
        // Nothing read: the lowest bound, never a size assumed.
        assert_eq!(chunk_on(&FactSet::new()), CHUNK_BYTES_LOWEST);
    }

    #[test]
    fn the_reservoir_rule_counts_the_worst_image_and_its_tapes() {
        // The machine of measure: 16 MiB of second level shared by four cores, a ceiling of
        // 1 MiB; the average tape of the worst image is under it.
        let machine = facts(16 << 20, 4, 128 << 10);
        let chunk = chunk_bytes_rule(&FactView::of_facts(&machine, &[CPU_LEVELS]));
        assert_eq!(chunk, 4 << 10);
        let worst = WorstImage {
            commands: GpuTapeSettings::COMMANDS_PER_IMAGE_DEFAULT,
            tapes: GpuTapeSettings::TAPES_PER_IMAGE_DEFAULT,
            images: GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_DEFAULT,
        };
        let kept = GpuKeptSettings::MAX_TAPES_DEFAULT;
        // 3 × (960 + 512) + 512.
        assert_eq!(chunks_rule(worst, chunk, kept), 4_928);
        assert_eq!(chunks_rule(worst, chunk, 0), 4_416);
        // Never under the lowest bound.
        let least = WorstImage {
            commands: COMMANDS_LOWEST,
            tapes: 0,
            images: 1,
        };
        assert_eq!(chunks_rule(least, CHUNK_BYTES_HIGHEST, 0), CHUNKS_LOWEST);
    }

    /// The machine of measure with `allowed` bytes of memory allowed to the process.
    fn allowed_on_the_machine(allowed: u64) -> FactSet {
        let mut machine = facts(16 << 20, 4, 128 << 10);
        machine.set(MEMORY_ALLOWED_BYTES, FactValue::Unsigned(allowed));
        machine
    }

    /// The worst image of the defaults.
    fn worst_of_the_defaults() -> WorstImage {
        WorstImage {
            commands: GpuTapeSettings::COMMANDS_PER_IMAGE_DEFAULT,
            tapes: GpuTapeSettings::TAPES_PER_IMAGE_DEFAULT,
            images: GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_DEFAULT,
        }
    }

    /// The ceiling of the reservoir and the chunk of the rule on `facts`, with the defaults.
    fn ceiling_on(facts: &FactSet) -> (u64, u32) {
        let view = FactView::of_facts(facts, &[CPU_LEVELS, MEMORY_ALLOWED_BYTES]);
        let chunk = chunk_bytes_rule(&view);
        (reservoir_max_rule(&view), chunk)
    }

    #[test]
    fn the_reservoir_rule_stays_under_its_share_of_memory() {
        const GIB: u64 = 1 << 30;
        let kept = GpuKeptSettings::MAX_TAPES_DEFAULT;
        let worst = worst_of_the_defaults();
        // 16 GiB allowed: a ceiling of an eighth, 2 GiB; a chunk of 4 MiB set by hand wants
        // 2 051 chunks, brought to 512.
        let (ceiling, chunk) = ceiling_on(&allowed_on_the_machine(16 * GIB));
        assert_eq!(ceiling, 2 * GIB);
        let large = CHUNK_BYTES_HIGHEST;
        assert_eq!(chunks_rule(worst, large, kept), 2_051);
        assert_eq!(
            chunks_under(chunks_rule(worst, large, kept), large, ceiling),
            512
        );
        // The defaults never bite: 4 928 chunks.
        assert_eq!(
            chunks_under(chunks_rule(worst, chunk, kept), chunk, ceiling),
            4_928
        );
        // 512 MiB allowed: the eighth (64 MiB) is under R × 4 (77 MiB), the ceiling is the
        // latter, and the reservoir still grows four segments.
        let (ceiling, chunk) = ceiling_on(&allowed_on_the_machine(GIB / 2));
        let rule = reservoir_rule_bytes(worst, chunk, kept);
        assert_eq!(rule, 4_928 * 4_096);
        assert_eq!(ceiling, rule * 4);
        assert_eq!(
            chunks_under(chunks_rule(worst, chunk, kept), chunk, ceiling),
            4_928
        );
        let mut options = TapeOptions::default();
        options.tape.chunk_bytes = chunk;
        options.tape.chunks = 4_928;
        options.tape.reservoir_max_bytes = ceiling;
        let sizes = options
            .sizes()
            .unwrap_or_else(|error| panic!("the defaults fit: {error}"));
        assert_eq!(sizes.growth_factor, 4);
    }

    #[test]
    fn the_reservoir_rule_says_why_it_is_lowered() {
        use crate::module::tests::journal_lines_after;

        let said = "the rule of gpu.tape.chunks gives";
        let machine = allowed_on_the_machine(16 << 30);
        let images = GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_DEFAULT;
        // The defaults: nothing said.
        let (ceiling, chunk) = ceiling_on(&machine);
        let mut options = TapeOptions::default();
        options.tape.chunk_bytes = chunk;
        options.tape.reservoir_max_bytes = ceiling;
        let before = t3dd_journal::newest_sequence();
        assert_eq!(check_reservoir(&machine, &options, images), Ok(()));
        let lines = journal_lines_after(before, GPU_CHANNEL, said)
            .unwrap_or_else(|error| panic!("the journal read: {error}"));
        assert_eq!(lines, 0);
        // A chunk of 4 MiB set by hand, the count of chunks its derived default: said once,
        // with its values.
        let rules = options.tape.chunks;
        options.tape.chunk_bytes = CHUNK_BYTES_HIGHEST;
        options.tape.chunks = 512;
        let before = t3dd_journal::newest_sequence();
        assert_eq!(check_reservoir(&machine, &options, images), Ok(()));
        let full =
            "the rule of gpu.tape.chunks gives 512 chunks rather than 2051: gpu.tape.chunk_bytes";
        let lines = journal_lines_after(before, GPU_CHANNEL, full)
            .unwrap_or_else(|error| panic!("the journal read: {error}"));
        assert_eq!(lines, 1);
        // The same chunk, the count of chunks set by hand: the value in force is not the one
        // lowered, nothing said (`sizes` judges it).
        options.tape.chunks = 2051;
        let before = t3dd_journal::newest_sequence();
        assert_eq!(check_reservoir(&machine, &options, images), Ok(()));
        let lines = journal_lines_after(before, GPU_CHANNEL, said)
            .unwrap_or_else(|error| panic!("the journal read: {error}"));
        assert_eq!(lines, 0);
        // The chunk of the rule, the ceiling set by hand under the reservoir of the rules: the
        // derived count lowered is said once, naming the ceiling.
        options.tape.chunk_bytes = chunk;
        options.tape.reservoir_max_bytes = u64::from(chunk) * 256;
        options.tape.chunks = 256;
        let before = t3dd_journal::newest_sequence();
        assert_eq!(check_reservoir(&machine, &options, images), Ok(()));
        // Below, never "set below": the ceiling may come from its own rule, not from a hand.
        let below = format!(
            "the rule of gpu.tape.chunks gives 256 chunks rather than {rules}: gpu.tape.reservoir_max_bytes ({} bytes) is below the reservoir of the rules",
            options.tape.reservoir_max_bytes
        );
        let lines = journal_lines_after(before, GPU_CHANNEL, &below)
            .unwrap_or_else(|error| panic!("the journal read: {error}"));
        assert_eq!(lines, 1);
        // The worst image past the memory allowed: refused, naming its setting.
        let small = allowed_on_the_machine(1 << 20);
        assert!(matches!(
            check_reservoir(&small, &options, images),
            Err(GpuError::WorstImagePastMemory { .. })
        ));
    }

    #[test]
    fn a_tape_size_out_of_its_range_is_refused() {
        let mut options = TapeOptions::default();
        options.tape.chunks = CHUNKS_HIGHEST + 1;
        assert!(matches!(
            options.sizes(),
            Err(GpuError::SettingOutOfRange {
                key: GpuTapeSettings::CHUNKS_NAME,
                ..
            })
        ));
        let sizes = TapeOptions::default()
            .sizes()
            .unwrap_or_else(|error| panic!("the defaults are inside their ranges: {error}"));
        assert_eq!(sizes.chunk_words, CHUNK_BYTES_LOWEST / WORD_BYTES);
        assert_eq!(sizes.push_words, PUSH_DATA_BYTES / WORD_BYTES);
    }

    /// The registry of the scheduler's sets and of the sets the pools read, frozen with
    /// `task.frame_workers`, `task.service_workers` and `task.max_participants` set on the
    /// command line to `frame`, `service` and `participants`.
    fn pools_registry(
        frame: u64,
        service: u64,
        participants: u64,
    ) -> t3dd_settings::SettingsRegistry {
        use t3dd_base::{HostKind, HostProfile};
        use t3dd_settings::{CommandLineSetting, EntryValue, SettingsBuilder};
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        t3dd_tasks::declare_sets(&mut builder).unwrap_or_else(|error| panic!("{error}"));
        for set in [GpuFlightSettings::DECL, GpuPoolSettings::DECL] {
            builder
                .add_set(crate::MODULE_NAME, set)
                .unwrap_or_else(|error| panic!("{error}"));
        }
        let given = [
            (TaskSettings::FRAME_WORKERS_NAME, frame),
            (TaskSettings::SERVICE_WORKERS_NAME, service),
            (TaskSettings::MAX_PARTICIPANTS_NAME, participants),
        ];
        let lines: Vec<CommandLineSetting> = given
            .iter()
            .zip(0..)
            .map(|(&(name, value), argument)| CommandLineSetting {
                target: Box::from(name),
                value: EntryValue::Value(SettingValue::Unsigned(value)),
                argument,
            })
            .collect();
        builder.add_command_line(&lines);
        builder
            .freeze()
            .unwrap_or_else(|error| panic!("the registry freezes: {error}"))
            .0
    }

    /// The effective common value of `name` in `registry`.
    fn effective(registry: &t3dd_settings::SettingsRegistry, name: &str) -> Option<u64> {
        t3dd_settings::test_support::common_value(registry, name)
            .and_then(|value| value.as_unsigned())
    }

    #[test]
    fn pool_rules_follow_the_scheduler_settings() {
        // 6 frame workers, 2 of service, 8 participants, 3 images in flight.
        let registry = pools_registry(6, 2, 8);
        assert_eq!(
            effective(&registry, GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_NAME),
            Some(3)
        );
        assert_eq!(effective(&registry, GpuPoolSettings::SPARE_NAME), Some(8));
        assert_eq!(
            effective(&registry, GpuPoolSettings::BACKGROUND_NAME),
            Some(6)
        );
        assert_eq!(
            effective(&registry, GpuPoolSettings::MAX_GROWTH_FACTOR_NAME),
            Some(4)
        );
        // 3 × 8 + (8 + 6) × 4, plus the surfaces of the rule of `gpu.surface.max`, 32, × 3.
        assert_eq!(
            effective(&registry, GpuPoolSettings::MAX_PER_QUEUE_NAME),
            Some(176)
        );
        // A case of image per worker that encodes.
        assert_eq!(
            effective(&registry, GpuPoolSettings::IMAGE_CASES_NAME),
            Some(8)
        );
        // No frame worker: the service workers alone.
        let registry = pools_registry(0, 2, 8);
        assert_eq!(effective(&registry, GpuPoolSettings::SPARE_NAME), Some(2));
        assert_eq!(
            effective(&registry, GpuPoolSettings::IMAGE_CASES_NAME),
            Some(2)
        );
        // 3 × 8 + (2 + 6) × 4 + 32 × 3.
        assert_eq!(
            effective(&registry, GpuPoolSettings::MAX_PER_QUEUE_NAME),
            Some(152)
        );
    }

    #[test]
    fn a_pool_rule_without_its_reads_takes_its_lowest_bound() {
        let facts = FactSet::new();
        let view = |reads: &'static [&'static str]| FactView::of_facts(&facts, reads);
        let spare = view(&[
            TaskSettings::FRAME_WORKERS_NAME,
            TaskSettings::SERVICE_WORKERS_NAME,
        ]);
        assert_eq!(pool_spare_rule(&spare), 1);
        let background = view(&[
            TaskSettings::SERVICE_WORKERS_NAME,
            GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_NAME,
        ]);
        assert_eq!(pool_background_rule(&background), 1);
        let per_queue = view(&[
            TaskSettings::MAX_PARTICIPANTS_NAME,
            GpuPoolSettings::SPARE_NAME,
            GpuPoolSettings::BACKGROUND_NAME,
            GpuPoolSettings::MAX_GROWTH_FACTOR_NAME,
            TaskSettings::FRAME_WORKERS_NAME,
            TaskSettings::SERVICE_WORKERS_NAME,
            GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_NAME,
        ]);
        // 3 × 2 + (1 + 1) × 4: the lowest participants of the scheduler, never zero, per image
        // in flight; plus the surfaces of the rule of `gpu.surface.max` on the same view, 32,
        // × 3 images.
        assert_eq!(pool_max_per_queue_rule(&per_queue), 110);
        let cases = view(&[
            TaskSettings::FRAME_WORKERS_NAME,
            TaskSettings::SERVICE_WORKERS_NAME,
        ]);
        assert_eq!(pool_image_cases_rule(&cases), IMAGE_CASES_LOWEST);
        // The default of the set is each rule on a view that reads nothing.
        let default = GpuPoolSettings::default();
        assert_eq!(
            (
                default.spare,
                default.background,
                default.max_growth_factor,
                default.max_per_queue,
                default.image_cases
            ),
            (1, 1, 4, 110, 1)
        );
        assert_eq!(
            TapeOptions::default().image_cases().map(NonZeroU32::get),
            Ok(1)
        );
    }

    #[test]
    fn a_pool_bound_under_the_starting_reservoirs_is_refused() {
        let with = |max_per_queue| TapeOptions {
            pools: GpuPoolSettings {
                spare: 4,
                background: 3,
                max_growth_factor: 4,
                max_per_queue,
                image_cases: 1,
            },
            ..TapeOptions::default()
        };
        assert!(matches!(
            with(6).pool_counts(),
            Err(GpuError::SettingOutOfRange {
                key: GpuPoolSettings::MAX_PER_QUEUE_NAME,
                value: 6,
                lowest: 7,
                highest: 1_048_576,
            })
        ));
        let counts = with(7)
            .pool_counts()
            .unwrap_or_else(|error| panic!("7 holds the two reservoirs: {error}"));
        assert_eq!(counts.max_per_queue.get(), 7);
        assert_eq!(counts.spare.get(), 4);
        assert_eq!(counts.background.get(), 3);
        // The bound of the setting alone admits 1, which the reservoirs refuse.
        let one = with(1);
        assert_eq!(one.max_per_queue().map(NonZeroU32::get), Ok(1));
        assert!(one.pool_counts().is_err());
        // Out of its range: refused by both.
        assert!(with(0).max_per_queue().is_err());
    }

    #[test]
    fn the_case_bound_inverts_the_rule_of_the_queue_bound() {
        let mut options = DeviceOptions::default();
        options.surfaces.surface.max = 32;
        options.objects.flight.images_in_flight_capacity = 3;
        let pools = options.tapes.pools.clone();
        let family = FamilyReserves {
            spare: pools.spare,
            background: pools.background,
            growth: pools.max_growth_factor,
            surfaces: 32,
            images: 3,
        };
        let bound = |options: &DeviceOptions| options.image_case_bound().map(NonZeroU32::get);
        // At the rule of the queue bound, B is the participants it was given.
        for participants in [8, 12, 4_096] {
            options.tapes.pools.max_per_queue = pool_max_per_queue_of(participants, family);
            assert_eq!(bound(&options), Ok(participants), "{participants}");
        }
        // At its floor, B is `image_cases`, admitted; one under, refused by its name.
        options.tapes.pools.image_cases = 4;
        let lowest = family.beside_parts() + 3 * 4;
        options.tapes.pools.max_per_queue = t3dd_base::saturated_u32_of(lowest);
        assert_eq!(bound(&options), Ok(4));
        options.tapes.pools.max_per_queue -= 1;
        assert_eq!(
            bound(&options),
            Err(GpuError::SettingOutOfRange {
                key: GpuPoolSettings::MAX_PER_QUEUE_NAME,
                value: lowest - 1,
                lowest,
                highest: u64::from(PER_QUEUE_HIGHEST),
            })
        );
        // At its highest bound, B is that of `gpu.pools.image_cases`.
        options.tapes.pools.max_per_queue = PER_QUEUE_HIGHEST;
        assert_eq!(bound(&options), Ok(IMAGE_CASES_HIGHEST));
        // Reservoirs whose places pass the highest bound: the growth is named, to lower.
        options.tapes.pools.spare = POOL_SPARE_HIGHEST;
        options.tapes.pools.background = POOL_BACKGROUND_HIGHEST;
        options.tapes.pools.max_growth_factor = POOL_GROWTH_HIGHEST;
        assert!(matches!(
            bound(&options),
            Err(GpuError::SettingOutOfRange {
                key: GpuPoolSettings::MAX_GROWTH_FACTOR_NAME,
                ..
            })
        ));
    }
}
