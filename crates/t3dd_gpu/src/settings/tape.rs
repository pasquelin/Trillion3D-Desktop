//! The settings of the command tapes: the size of a chunk and how many the reservoir of a
//! device holds, the worst image it holds without a refusal, the floor of a block of encoding,
//! the bytes a pass pushes to its shaders and the tapes kept from one image to the next. Each
//! default and each bound is written once, here; `TapeOptions::sizes` is the one place that
//! applies them, at the opening.

use t3dd_base::{BuildSetting, build_setting};
use t3dd_reflect::Reflect;
use t3dd_settings::{FactView, SettingValue, Settings};

use crate::model::error::GpuError;
use crate::settings::memory::{GpuFlightSettings, PERMILLE, within};
use crate::tape::format::TYPICAL_COMMAND_WORDS;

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
/// Setting bound (gpu.push_data_bytes): `standard:` the least push constants Vulkan
/// guarantees.
pub(crate) const PUSH_DATA_LOWEST: u64 = 128;
/// Setting bound (gpu.push_data_bytes): `standard:` the largest root signature of Direct3D 12
/// (64 words of 32 bits), which a larger block could not hold in root constants.
pub(crate) const PUSH_DATA_HIGHEST: u64 = 256;

/// The levels of cores, from the fastest.
const LEVELS: &str = "cpu.levels";
/// The memory page of the machine.
const PAGE: &str = "memory.page_bytes";
/// The share of the second-level cache a chunk aims at.
const CHUNK_PERMILLE: &str = "gpu.tape.chunk_l2_permille";
/// The size of a chunk.
const CHUNK_BYTES: &str = "gpu.tape.chunk_bytes";
/// The commands an image holds without a refusal.
const COMMANDS: &str = "gpu.tape.commands_per_image";
/// The tapes of the worst image.
const TAPES: &str = "gpu.tape.tapes_per_image";
/// The images in flight.
const IMAGES: &str = "gpu.images_in_flight_capacity";
/// The tapes kept.
const KEPT_TAPES: &str = "gpu.kept.max_tapes";

/// The value of the unsigned setting `name` the view reads.
fn setting_unsigned(view: &FactView<'_>, name: &str) -> Option<u64> {
    view.setting(name).and_then(SettingValue::as_unsigned)
}

/// The unsigned setting `name` the view reads, else `default`.
fn setting_or(view: &FactView<'_>, name: &str, default: u32) -> u32 {
    setting_unsigned(view, name)
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(default)
}

/// W, the bytes of the worst image: `commands` commands of `TYPICAL_COMMAND_WORDS` words.
fn worst_image_bytes(commands: u32) -> u64 {
    u64::from(commands).saturating_mul(u64::from(TYPICAL_COMMAND_WORDS * WORD_BYTES))
}

/// The ceiling of a chunk: the share `permille` of the cache of one core of the fastest level
/// of cores in use, its second level (`l2_bytes ÷ cores_per_l2`), else its first level of data,
/// else the page of the memory; `None` with nothing read.
fn cache_ceiling(view: &FactView<'_>) -> Option<u64> {
    let permille = setting_or(
        view,
        CHUNK_PERMILLE,
        GpuTapeSettings::CHUNK_L2_PERMILLE_DEFAULT,
    );
    let level = view
        .levels(LEVELS)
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
    let cache = l2_share.or(l1d).or_else(|| view.unsigned(PAGE))?;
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
    let power = share.checked_ilog2().map_or(0, |power| 1_u64 << power);
    u32::try_from(power)
        .unwrap_or(CHUNK_BYTES_HIGHEST)
        .clamp(CHUNK_BYTES_LOWEST, CHUNK_BYTES_HIGHEST)
}

/// `gpu.tape.chunk_bytes` on the facts and the settings the view reads: `chunk_bytes_of` under
/// the ceiling of the cache.
pub(crate) fn chunk_bytes_rule(view: &FactView<'_>) -> u32 {
    chunk_bytes_of(
        cache_ceiling(view),
        setting_or(view, COMMANDS, GpuTapeSettings::COMMANDS_PER_IMAGE_DEFAULT),
        setting_or(view, TAPES, GpuTapeSettings::TAPES_PER_IMAGE_DEFAULT),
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
    u32::try_from(chunks)
        .unwrap_or(CHUNKS_HIGHEST)
        .clamp(CHUNKS_LOWEST, CHUNKS_HIGHEST)
}

/// `gpu.tape.chunks` as a default derived from the settings it reads; the size of a chunk is
/// the one set, else the one of its own rule.
fn chunks_setting_rule(view: &FactView<'_>) -> SettingValue {
    let chunk_bytes = setting_unsigned(view, CHUNK_BYTES)
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or_else(|| chunk_bytes_rule(view));
    let worst = WorstImage {
        commands: setting_or(view, COMMANDS, GpuTapeSettings::COMMANDS_PER_IMAGE_DEFAULT),
        tapes: setting_or(view, TAPES, GpuTapeSettings::TAPES_PER_IMAGE_DEFAULT),
        images: setting_or(
            view,
            IMAGES,
            GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_DEFAULT,
        ),
    };
    SettingValue::Unsigned(u64::from(chunks_rule(
        worst,
        chunk_bytes,
        setting_or(view, KEPT_TAPES, GpuKeptSettings::MAX_TAPES_DEFAULT),
    )))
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
                                reads = ["cpu.levels", "memory.page_bytes", "gpu.tape.chunk_l2_permille",
                                         "gpu.tape.commands_per_image", "gpu.tape.tapes_per_image"]),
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
    /// kept. Empty of a chunk, a recorder refuses its whole pass (`gpu.tape_full`), and the
    /// reservoir grows at the next service point, up to `gpu.tape.max_growth_factor` times.
    #[reflect(range(CHUNKS_LOWEST..=CHUNKS_HIGHEST), unit = "count(chunks)")]
    #[setting(default = derived(chunks_setting_rule,
                                reads = ["cpu.levels", "memory.page_bytes", "gpu.tape.chunk_l2_permille",
                                         "gpu.tape.chunk_bytes", "gpu.tape.commands_per_image",
                                         "gpu.tape.tapes_per_image",
                                         "gpu.images_in_flight_capacity", "gpu.kept.max_tapes"]),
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
    #[reflect(range(GROWTH_LOWEST..=GROWTH_HIGHEST), unit = "count(times)")]
    #[setting(default = 4, machine = none,
              origin = "to_measure: P3, bench/rendu-1m-instances; a reservoir that had to grow fourfold no longer answers a peak",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the queue of the free chunks and the places of the segments are reserved at the opening"))]
    pub max_growth_factor: u32,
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

/// The setting `gpu.kept.max_tapes`.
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
              takes_effect = build(reason = "the form of the shaders depends on it"))]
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
    /// The sizes these options give, each value checked against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration: only a
    /// code that fills these options by hand, without the registry, can give one.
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
        Ok(TapeSizes {
            chunk_words: chunk_bytes / WORD_BYTES,
            chunks,
            growth_factor,
            push_words: PUSH_DATA_BYTES.div_ceil(WORD_BYTES),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_base::NameKey;
    use t3dd_settings::{CpuLevel, FactSet, FactValue};

    /// A machine whose fastest level has `l2` bytes shared by `cores`, `l1d` of first level.
    fn facts(l2: u64, cores: u32, l1d: u64) -> FactSet {
        let mut facts = FactSet::new();
        let level = CpuLevel {
            name: NameKey::new("performance").unwrap_or_else(|error| panic!("{error}")),
            available: 4,
            max: 4,
            l1d_bytes: l1d,
            l2_bytes: l2,
            cores_per_l2: cores,
        };
        facts.set(LEVELS, FactValue::Levels(Box::new([level])));
        facts
    }

    /// The ceiling of the cache on `facts`, the average tape of the worst image large enough
    /// never to be the smaller.
    fn chunk_on(facts: &FactSet) -> u32 {
        let ceiling = cache_ceiling(&FactView::of_facts(
            facts,
            &["cpu.levels", "memory.page_bytes"],
        ));
        chunk_bytes_of(ceiling, COMMANDS_HIGHEST, TAPES_LOWEST)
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
        paged.set(PAGE, FactValue::Unsigned(64 << 10));
        assert_eq!(chunk_on(&paged), 16 << 10);
        // Nothing read: the lowest bound, never a size assumed.
        assert_eq!(chunk_on(&FactSet::new()), CHUNK_BYTES_LOWEST);
    }

    #[test]
    fn the_reservoir_rule_counts_the_worst_image_and_its_tapes() {
        // The machine of measure: 16 MiB of second level shared by four cores, a ceiling of
        // 1 MiB; the average tape of the worst image is under it.
        let machine = facts(16 << 20, 4, 128 << 10);
        let chunk = chunk_bytes_rule(&FactView::of_facts(&machine, &["cpu.levels"]));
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

    #[test]
    fn a_tape_size_out_of_its_range_is_refused() {
        let mut options = TapeOptions::default();
        options.tape.chunks = CHUNKS_HIGHEST + 1;
        assert!(matches!(
            options.sizes(),
            Err(GpuError::SettingOutOfRange {
                key: "gpu.tape.chunks",
                ..
            })
        ));
        let sizes = TapeOptions::default()
            .sizes()
            .unwrap_or_else(|error| panic!("the defaults are inside their ranges: {error}"));
        assert_eq!(sizes.chunk_words, CHUNK_BYTES_LOWEST / WORD_BYTES);
        assert_eq!(sizes.push_words, PUSH_DATA_BYTES / WORD_BYTES);
    }
}
