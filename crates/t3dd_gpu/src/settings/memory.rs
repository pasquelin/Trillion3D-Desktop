//! The settings of the memory of a device: its tables of binding, its heaps, its upload ring,
//! its queue of retirements, its handles and the thresholds of its pressure. Each default and
//! each bound is written once, here. A setting left empty takes its rule, applied once at the
//! opening on the profile of the adapter (its budget as listed, its limits, the size of one
//! of its descriptors): `ObjectOptions::sizes` is that one place, which the layer and every
//! realization read alike.

use core::num::NonZeroUsize;
use core::ops::RangeInclusive;

use t3dd_base::HasErrorCode;
use t3dd_journal::journal;
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::{CombinationError, SettingRef, SettingSetValue, Settings};

use crate::device::GpuDevice;
use crate::memory::heap::GROWTH;
use crate::memory::kinds::MemoryKind;
use crate::model::capability::CapabilityProfile;
use crate::model::error::GpuError;
use crate::module::GPU_CHANNEL;

/// Carries to the open `device` what `values` changed of the settings that take effect at
/// once: `gpu.heap.dedicated_min_*` and `gpu.memory.*`; any other set is left to its own
/// taking of effect. A value the device refuses leaves the former one, said in the journal.
/// Off the frame, from the module: once at its installation, then once per change, at node S3.
pub(crate) fn carry_memory_setting(device: &GpuDevice, values: &dyn SettingSetValue) {
    if let Some(heap) = value_as::<GpuHeapSettings>(values) {
        let carried =
            device.set_dedicated_min_bytes(heap.dedicated_min_bytes, heap.dedicated_min_permille);
        if let Err(error) = carried {
            journal!(
                warn,
                GPU_CHANNEL,
                t3dd_base::joined_text!(
                    GpuHeapSettings::DEDICATED_MIN_BYTES_NAME,
                    " and ",
                    GpuHeapSettings::DEDICATED_MIN_PERMILLE_NAME,
                    " refused by the open device ({}): the former threshold is kept"
                ),
                error.code()
            );
        }
    } else if let Some(memory) = value_as::<GpuMemorySettings>(values) {
        device.set_memory_settings(memory);
    }
}

/// The thousandths of a whole, the unit of every share `…_permille`: the foundation's.
pub(crate) use t3dd_base::PERMILLE;

/// Setting bound (gpu.images_in_flight_capacity): two images in flight at least, the one the
/// GPU runs and the one recorded.
pub(crate) const IMAGES_IN_FLIGHT_LOWEST: u32 = 2;
/// Setting bound (gpu.images_in_flight_capacity): at most four.
pub(crate) const IMAGES_IN_FLIGHT_HIGHEST: u32 = 4;

/// The setting `gpu.images_in_flight_capacity`.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.flight_settings", version = 1, default)]
#[settings(domain = "gpu", group = none)]
pub struct GpuFlightSettings {
    /// The images in flight the rings of the device are reserved for.
    #[reflect(range(IMAGES_IN_FLIGHT_LOWEST..=IMAGES_IN_FLIGHT_HIGHEST), unit = "count(images)")]
    #[setting(default = 3, machine = none,
              origin = "reasoning: at most two images in flight (T-LAT-2), plus the one being recorded; the rings are reserved for this number",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the rings are reserved at the opening"))]
    pub images_in_flight_capacity: u32,
}

/// Setting bound (gpu.table.resource_slots): the fewest cases of the resource table.
pub(crate) const RESOURCE_SLOTS_LOWEST: u32 = 1_024;
/// Setting bound (gpu.table.resource_slots): the most cases of the resource table.
pub(crate) const RESOURCE_SLOTS_HIGHEST: u32 = 16_777_216;
/// Setting bound (gpu.table.sampler_slots): the fewest cases of the sampler table.
pub const SAMPLER_SLOTS_LOWEST: u32 = 16;
/// Setting bound (gpu.table.sampler_slots): the most cases of the sampler table.
pub(crate) const SAMPLER_SLOTS_HIGHEST: u32 = 1_048_576;
/// Setting bound (gpu.table.memory_permille): the least share of the budget.
pub(crate) const TABLE_PERMILLE_LOWEST: u32 = 1;
/// Setting bound (gpu.table.memory_permille): the most share of the budget.
pub(crate) const TABLE_PERMILLE_HIGHEST: u32 = 200;

/// The settings `gpu.table.*`: the sizes of the two tables a shader reads by index.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.table_settings", version = 1, default)]
#[settings(domain = "gpu.table", group = none)]
pub struct GpuTableSettings {
    /// The cases of the resource table. Empty (`{}` in a file, `null` in JSON): the rule, the
    /// smaller of the device's limit and of the budget × `gpu.table.memory_permille` ÷ the size
    /// of one descriptor read, applied at the opening.
    #[reflect(range(RESOURCE_SLOTS_LOWEST..=RESOURCE_SLOTS_HIGHEST), unit = "count(slots)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule, the smaller of the limit read and of a share of the budget read, applied at the opening",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the table is made at the opening and never grows"))]
    pub resource_slots: Option<u32>,

    /// The cases of the sampler table. Empty: the rule, the smaller of the device's limit and of
    /// `gpu.table.sampler_slots_ceiling`, applied at the opening.
    #[reflect(range(SAMPLER_SLOTS_LOWEST..=SAMPLER_SLOTS_HIGHEST), unit = "count(slots)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule, the smaller of the limit read and of the ceiling, applied at the opening",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the table is made at the opening and never grows"))]
    pub sampler_slots: Option<u32>,

    /// The most cases the rule of `gpu.table.sampler_slots` gives, whatever a card holds; a size
    /// set there passes it.
    #[reflect(range(SAMPLER_SLOTS_LOWEST..=SAMPLER_SLOTS_HIGHEST), unit = "count(slots)")]
    #[setting(default = 2_048, machine = none,
              origin = "standard: the most samplers a table of Direct3D 12 shows its shaders; equal descriptions share one case, so that a game takes a few",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the table is made at the opening and never grows"))]
    pub sampler_slots_ceiling: u32,

    /// The share of the budget the resource table may take, in thousandths.
    #[reflect(range(TABLE_PERMILLE_LOWEST..=TABLE_PERMILLE_HIGHEST), unit = "count(permille)")]
    #[setting(default = 10, machine = none,
              origin = "to_measure: B-GPU-1; the table takes no more than 1 % of the budget",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the table is made at the opening and never grows"))]
    pub memory_permille: u32,
}

/// Setting bound (gpu.heap.block_bytes): the smallest block of a heap, 4 MiB.
pub(crate) const BLOCK_BYTES_LOWEST: u64 = 4 << 20;
/// Setting bound (gpu.heap.block_bytes): the largest block of a heap, 1 GiB.
pub(crate) const BLOCK_BYTES_HIGHEST: u64 = 1 << 30;
/// Setting bound (gpu.heap.blocks_per_budget): the fewest blocks the budget is cut in.
pub(crate) const BLOCKS_PER_BUDGET_LOWEST: u32 = 8;
/// Setting bound (gpu.heap.blocks_per_budget): the most blocks the budget is cut in.
pub(crate) const BLOCKS_PER_BUDGET_HIGHEST: u32 = 4_096;
/// Setting default (gpu.heap.block_bytes_ceiling): the most a block takes by the rule, 256 MiB.
pub const BLOCK_BYTES_CEILING_DEFAULT: u64 = 256 << 20;
/// Setting default (gpu.heap.first_block_bytes): the first block of a kind, 32 MiB.
pub const FIRST_BLOCK_BYTES_DEFAULT: u64 = 32 << 20;
/// Setting default (gpu.heap.blocks_per_budget): the budget cut in 64 blocks.
pub const BLOCKS_PER_BUDGET_DEFAULT: u32 = 64;
/// Setting bound (gpu.heap.dedicated_min_bytes): the smallest size of an allocation of its
/// own, 64 KiB.
pub(crate) const DEDICATED_MIN_LOWEST: u64 = 64 << 10;
/// Setting bound (gpu.heap.dedicated_min_bytes): the largest, 1 GiB.
pub(crate) const DEDICATED_MIN_HIGHEST: u64 = 1 << 30;
/// Setting bound (gpu.heap.dedicated_min_permille): the least share of a block.
pub(crate) const DEDICATED_PERMILLE_LOWEST: u32 = 1;
/// Setting bound (gpu.heap.dedicated_min_permille): a whole block; beyond it, a resource does
/// not fit a block anyway.
pub(crate) const DEDICATED_PERMILLE_HIGHEST: u32 = 1_000;
/// Setting default (gpu.heap.dedicated_min_permille): half a block.
pub const DEDICATED_PERMILLE_DEFAULT: u32 = 500;

/// The settings `gpu.heap.*`: the blocks durable resources live in.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.heap_settings", version = 1, default)]
#[settings(domain = "gpu.heap", group = none)]
pub struct GpuHeapSettings {
    /// The size of every block of a heap. Empty: the rule, the largest block is the budget ÷
    /// `gpu.heap.blocks_per_budget`, at most `gpu.heap.block_bytes_ceiling`, rounded down to a
    /// power of two, within the bounds, applied at the opening; the first block of a kind of
    /// memory takes `gpu.heap.first_block_bytes`, and each next one twice the largest open.
    #[reflect(range(BLOCK_BYTES_LOWEST..=BLOCK_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = None, machine = none,
              origin = "to_measure: B-GPU-5; empty is the rule on the budget read, applied at the opening",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the blocks are cut at the opening"))]
    pub block_bytes: Option<u64>,

    /// The most bytes the rule of `gpu.heap.block_bytes` gives the largest block, whatever the
    /// budget of the card; a size set there passes it.
    #[reflect(range(BLOCK_BYTES_LOWEST..=BLOCK_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = BLOCK_BYTES_CEILING_DEFAULT, machine = none,
              origin = "reasoning: the largest block the open allocators of graphics memory take by default on a large heap, whatever its size; to_measure: B-GPU-5",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the blocks are cut at the opening"))]
    pub block_bytes_ceiling: u64,

    /// The bytes of the first block of a kind of memory, when `gpu.heap.block_bytes` is empty:
    /// each next one takes twice the largest open of its kind, up to the largest block; a block
    /// is always large enough for the resource that opens it.
    #[reflect(range(BLOCK_BYTES_LOWEST..=BLOCK_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = FIRST_BLOCK_BYTES_DEFAULT, machine = none,
              origin = "reasoning: an eighth of the largest block, as the open allocators of graphics memory begin: a small scene takes a small block, a large one reaches the largest in three doublings; to_measure: B-GPU-5",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the blocks are cut at the opening"))]
    pub first_block_bytes: u64,

    /// The blocks the budget is cut in, by the rule of `gpu.heap.block_bytes`.
    #[reflect(range(BLOCKS_PER_BUDGET_LOWEST..=BLOCKS_PER_BUDGET_HIGHEST), unit = "count(blocks)")]
    #[setting(default = BLOCKS_PER_BUDGET_DEFAULT, machine = none,
              origin = "to_measure: B-GPU-5",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the blocks are cut at the opening"))]
    pub blocks_per_budget: u32,

    /// From this size on, a resource has an allocation of its own. Empty: the rule, the largest block
    /// × `gpu.heap.dedicated_min_permille` ÷ 1 000, within the bounds.
    #[reflect(range(DEDICATED_MIN_LOWEST..=DEDICATED_MIN_HIGHEST), unit = "bytes")]
    #[setting(default = None, machine = none,
              origin = "to_measure: B-GPU-5; empty is the rule on the block and its share",
              sources = "project, platform, user, session", writer = author)]
    pub dedicated_min_bytes: Option<u64>,

    /// The share of a block, in thousandths, from which a resource has an allocation of its
    /// own, when `gpu.heap.dedicated_min_bytes` is empty.
    #[reflect(range(DEDICATED_PERMILLE_LOWEST..=DEDICATED_PERMILLE_HIGHEST), unit = "count(permille)")]
    #[setting(default = DEDICATED_PERMILLE_DEFAULT, machine = none,
              origin = "to_measure: B-GPU-5",
              sources = "project, platform, user, session", writer = author)]
    pub dedicated_min_permille: u32,
}

/// Setting bound (gpu.upload.bytes_per_image): the smallest region of the upload ring, 1 MiB.
pub(crate) const UPLOAD_BYTES_LOWEST: u64 = 1 << 20;
/// Setting bound (gpu.upload.bytes_per_image): the largest, 1 GiB.
pub(crate) const UPLOAD_BYTES_HIGHEST: u64 = 1 << 30;
/// Setting bound (gpu.upload.memory_permille): the least share of the budget.
pub(crate) const UPLOAD_PERMILLE_LOWEST: u32 = 1;
/// Setting bound (gpu.upload.memory_permille): the most share of the budget.
pub(crate) const UPLOAD_PERMILLE_HIGHEST: u32 = 200;
/// Setting default (gpu.upload.bytes_per_image_ceiling): the most a region opens with by the
/// rule, 8 MiB.
pub const UPLOAD_BYTES_CEILING_DEFAULT: u64 = 8 << 20;
/// Setting bound (gpu.upload.grow_permille): the least share of a region, in thousandths.
pub(crate) const UPLOAD_GROW_LOWEST: u32 = 100;
/// Setting bound (gpu.upload.grow_permille): a whole region, which nothing passes: the ring grows
/// after a refusal only.
pub(crate) const UPLOAD_GROW_HIGHEST: u32 = 1_000;
/// Setting default (gpu.upload.grow_permille): half a region.
pub const UPLOAD_GROW_DEFAULT: u32 = 500;
/// Setting bound (gpu.upload.background_regions): none, no upload outside an image.
pub(crate) const UPLOAD_BACKGROUND_LOWEST: u32 = 0;
/// Setting bound (gpu.upload.background_regions): at most 64.
pub(crate) const UPLOAD_BACKGROUND_HIGHEST: u32 = 64;

/// The settings `gpu.upload.*`: the ring the processor writes small data through.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.upload_settings", version = 1, default)]
#[settings(domain = "gpu.upload", group = none)]
pub struct GpuUploadSettings {
    /// The region of the upload ring of one image in flight, at the opening: the ring grows with
    /// the need. Empty: the rule, the budget × `gpu.upload.memory_permille` ÷
    /// `gpu.images_in_flight_capacity`, at most `gpu.upload.bytes_per_image_ceiling`.
    #[reflect(range(UPLOAD_BYTES_LOWEST..=UPLOAD_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule on the budget read, applied at the opening",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(resource("upload_ring"), reason = "the ring is reserved for its regions"))]
    pub bytes_per_image: Option<u64>,

    /// The most bytes the rule of `gpu.upload.bytes_per_image` gives a region at the opening,
    /// whatever the budget of the card; a size set there passes it, and so does a growth.
    #[reflect(range(UPLOAD_BYTES_LOWEST..=UPLOAD_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = UPLOAD_BYTES_CEILING_DEFAULT, machine = none,
              origin = "to_measure: bench/gpu-enregistrement; several times what an image of a simple scene uploads, and the ring grows with the need",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(resource("upload_ring"), reason = "the ring is reserved for its regions"))]
    pub bytes_per_image_ceiling: u64,

    /// The share of a region, in thousandths, past which what an image took asks regions twice as
    /// large at the next service points, before an upload is refused. 1 000: the ring grows after
    /// a refusal only.
    #[reflect(range(UPLOAD_GROW_LOWEST..=UPLOAD_GROW_HIGHEST), unit = "count(permille)")]
    #[setting(default = UPLOAD_GROW_DEFAULT, machine = none,
              origin = "reasoning: a demand that doubles from one image to the next still holds; to_measure: bench/gpu-enregistrement",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(resource("upload_ring"), reason = "the ring is reserved for its regions"))]
    pub grow_permille: u32,

    /// The share of the budget the image regions of the upload ring may take, in thousandths;
    /// the background regions come on top of it.
    #[reflect(range(UPLOAD_PERMILLE_LOWEST..=UPLOAD_PERMILLE_HIGHEST), unit = "count(permille)")]
    #[setting(default = 8, machine = none,
              origin = "to_measure: bench/gpu-enregistrement",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(resource("upload_ring"), reason = "the ring is reserved for its regions"))]
    pub memory_permille: u32,

    /// The background regions of the upload ring, each as large as the region of an image,
    /// after the regions of the images: what a submission outside an image uploads into. 0:
    /// no upload outside an image.
    #[reflect(range(UPLOAD_BACKGROUND_LOWEST..=UPLOAD_BACKGROUND_HIGHEST), unit = "count(regions)")]
    #[setting(default = 1, machine = none,
              origin = "reasoning: one loading that uploads at a time per device, a second one waiting for the value of the first and the next service point (refusal counted); a bulk loading goes through the direct reading to the card",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(resource("upload_ring"), reason = "the ring is reserved for its regions"))]
    pub background_regions: u32,
}

/// Setting bound (gpu.retire.capacity): the fewest requests the queue of retirements holds.
pub(crate) const RETIRE_CAPACITY_LOWEST: u32 = 1_024;
/// Setting bound (gpu.retire.capacity): the most.
pub(crate) const RETIRE_CAPACITY_HIGHEST: u32 = 16_777_216;

/// The setting `gpu.retire.capacity`.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.retire_settings", version = 1, default)]
#[settings(domain = "gpu.retire", group = none)]
pub struct GpuRetireSettings {
    /// The requests the queue of retirements holds; full, a destruction is refused and said.
    #[reflect(range(RETIRE_CAPACITY_LOWEST..=RETIRE_CAPACITY_HIGHEST), unit = "count(requests)")]
    #[setting(default = 65_536, machine = none,
              origin = "reasoning: the destructions of several images of progressive loading; a full queue refuses and says so",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the queue is reserved at the opening"))]
    pub capacity: u32,
}

/// Setting bound (gpu.bind.neutral_buffer_bytes): the smallest neutral buffer, one
/// multiple of its step.
pub(crate) const NEUTRAL_BUFFER_LOWEST: u32 = 16;
/// Setting bound (gpu.bind.neutral_buffer_bytes): the largest.
pub(crate) const NEUTRAL_BUFFER_HIGHEST: u32 = 16_777_216;
/// Setting bound (gpu.bind.neutral_buffer_bytes): its size is a multiple of this, the
/// alignment of a constant read by a shader.
pub(crate) const NEUTRAL_BUFFER_STEP: u32 = 16;

/// The setting `gpu.bind.neutral_buffer_bytes`.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.bind_settings", version = 1, default)]
#[settings(domain = "gpu.bind", group = none, check = neutral_buffer_valid)]
pub struct GpuBindSettings {
    /// The size of the neutral buffer whose address the case of a buffer view released holds:
    /// a read of a stale index within it reads zeros, never a memory given back. Made where
    /// the API has no null descriptor for it, one allocation per device at the opening.
    #[reflect(range(NEUTRAL_BUFFER_LOWEST..=NEUTRAL_BUFFER_HIGHEST), unit = "bytes")]
    #[setting(default = 65_536, machine = none,
              origin = "reasoning: the largest range a constant buffer view gives at once under Direct3D 12 (4096 elements of 16 bytes), the usual range of a uniform buffer under Vulkan",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the neutral buffer is made at the opening"))]
    pub neutral_buffer_bytes: u32,
}

/// The settings `gpu.bind.neutral_buffer_bytes` refuses: the one setting of the set.
const NEUTRAL_BUFFER_IN_CAUSE: &[&str] = &[GpuBindSettings::NEUTRAL_BUFFER_BYTES_NAME];

/// The check of `gpu.bind.neutral_buffer_bytes`: a multiple of its step.
fn neutral_buffer_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let value = set.read(GpuBindSettings::NEUTRAL_BUFFER_BYTES.field);
    match value.as_unsigned() {
        Some(bytes) if !bytes.is_multiple_of(u64::from(NEUTRAL_BUFFER_STEP)) => {
            Err(CombinationError {
                settings: NEUTRAL_BUFFER_IN_CAUSE,
                reason: t3dd_base::joined_text!(
                    GpuBindSettings::NEUTRAL_BUFFER_BYTES_NAME,
                    " is a multiple of the alignment of a constant a shader reads"
                ),
            })
        }
        _ => Ok(()),
    }
}

/// Setting bound (gpu.memory.*): the least share of the budget a threshold sits at.
pub(crate) const PRESSURE_PERMILLE_LOWEST: u32 = 100;
/// Setting bound (gpu.memory.*): the whole budget.
pub(crate) const PRESSURE_PERMILLE_HIGHEST: u32 = 1_000;
/// Setting bound (gpu.memory.list_limit): one entry at least, so that a page moves forward.
pub(crate) const LIST_LIMIT_LOWEST: u32 = 1;
/// Setting bound (gpu.memory.list_limit): the default of `command.list_limit_max`, which a
/// crate of a module does not read; a page of this many entries holds under 200 KiB in JSON.
pub(crate) const LIST_LIMIT_HIGHEST: u32 = 1_000;

/// The settings `gpu.memory.*`: the two thresholds of the pressure, and the page of the
/// commands that list the resources.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.memory_settings", version = 1, default)]
#[settings(domain = "gpu.memory", group = none, check = thresholds_ordered)]
pub struct GpuMemorySettings {
    /// From this share of the budget in use, the pressure is `warning`.
    #[reflect(range(PRESSURE_PERMILLE_LOWEST..=PRESSURE_PERMILLE_HIGHEST), unit = "count(permille)")]
    #[setting(default = 850, machine = none,
              origin = "to_measure: under simulated pressure (memory_pressure_trims); two margins under the budget the system gives, warn first",
              sources = "project, platform, user, session", writer = author)]
    pub warning_permille: u32,

    /// From this share of the budget in use, the pressure is `critical`: the service point
    /// gives the empty blocks of the heaps back.
    #[reflect(range(PRESSURE_PERMILLE_LOWEST..=PRESSURE_PERMILLE_HIGHEST), unit = "count(permille)")]
    #[setting(default = 950, machine = none,
              origin = "to_measure: under simulated pressure (memory_pressure_trims); two margins under the budget the system gives, give the empty blocks back then",
              sources = "project, platform, user, session", writer = author)]
    pub critical_permille: u32,

    /// The entries of a page of `gpu.resource.list` when its `limit` is absent or 0; a
    /// `limit` asked is at most the highest bound of this setting.
    #[reflect(range(LIST_LIMIT_LOWEST..=LIST_LIMIT_HIGHEST), unit = "count(entries)")]
    #[setting(default = 100, machine = none,
              origin = "reasoning: the page of command.list_limit, which a crate of a module does not read; an entry of gpu.resource.list holds under 200 bytes in JSON, a page under 20 KiB",
              sources = "project, platform, user, session", writer = author)]
    pub list_limit: u32,
}

/// The settings the order of the thresholds refuses.
const THRESHOLDS_IN_CAUSE: &[&str] = &[
    GpuMemorySettings::WARNING_PERMILLE_NAME,
    GpuMemorySettings::CRITICAL_PERMILLE_NAME,
];

/// The check of the thresholds: the warning comes no later than the critical one.
fn thresholds_ordered(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    CombinationError::unless_at_most(
        set,
        (
            GpuMemorySettings::WARNING_PERMILLE.field,
            GpuMemorySettings::CRITICAL_PERMILLE.field,
        ),
        CombinationError {
            settings: THRESHOLDS_IN_CAUSE,
            reason: t3dd_base::joined_text!(
                GpuMemorySettings::WARNING_PERMILLE_NAME,
                " is at most ",
                GpuMemorySettings::CRITICAL_PERMILLE_NAME
            ),
        },
    )
}

/// Setting bound (gpu.objects.*): the fewest objects of one kind.
pub(crate) const OBJECTS_LOWEST: u32 = 64;
/// Setting bound (gpu.objects.*): the most objects of one kind.
pub(crate) const OBJECTS_HIGHEST: u32 = 16_777_216;
/// Setting default (gpu.objects.*): the pipelines and the acceleration structures; a whole
/// game counts a few thousands of each.
pub const OBJECTS_PIPELINES_AND_ACCELS: u32 = 65_536;
/// Setting bound (gpu.objects.table_chunk_slots): `reasoning:` the fewest objects of one kind,
/// a chunk at least as large as the smallest table.
pub(crate) const TABLE_CHUNK_SLOTS_LOWEST: u32 = 64;
/// Setting bound (gpu.objects.table_chunk_slots): `reasoning:` a mebi of cases, past which one
/// chunk holds every table the settings admit.
pub(crate) const TABLE_CHUNK_SLOTS_HIGHEST: u32 = 1_048_576;

/// The settings `gpu.objects.*`: how many objects of each kind a device holds.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.object_settings", version = 1, default)]
#[settings(domain = "gpu.objects", group = none)]
pub struct GpuHandleSettings {
    /// The buffers. Empty: the rule, the cases of the resource table.
    #[reflect(range(OBJECTS_LOWEST..=OBJECTS_HIGHEST), unit = "count(objects)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the size of the resource table, applied at the opening",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the tables of handles are reserved at the opening"))]
    pub max_buffers: Option<u32>,

    /// The textures. Empty: the rule, the cases of the resource table.
    #[reflect(range(OBJECTS_LOWEST..=OBJECTS_HIGHEST), unit = "count(objects)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the size of the resource table, applied at the opening",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the tables of handles are reserved at the opening"))]
    pub max_textures: Option<u32>,

    /// The pipelines.
    #[reflect(range(OBJECTS_LOWEST..=OBJECTS_HIGHEST), unit = "count(objects)")]
    #[setting(default = OBJECTS_PIPELINES_AND_ACCELS, machine = none,
              origin = "to_measure: in P3; a whole game counts a few thousands",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the tables of handles are reserved at the opening"))]
    pub max_pipelines: u32,

    /// The acceleration structures.
    #[reflect(range(OBJECTS_LOWEST..=OBJECTS_HIGHEST), unit = "count(objects)")]
    #[setting(default = OBJECTS_PIPELINES_AND_ACCELS, machine = none,
              origin = "to_measure: in P3; a whole game counts a few thousands",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the tables of handles are reserved at the opening"))]
    pub max_accels: u32,

    /// The heaps, the blocks of the device's own heaps included. Empty: the rule, the budget ÷
    /// `gpu.heap.block_bytes`, plus the smaller blocks each kind of memory begins with.
    #[reflect(range(OBJECTS_LOWEST..=OBJECTS_HIGHEST), unit = "count(objects)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the budget read divided by the block, applied at the opening",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the tables of handles are reserved at the opening"))]
    pub max_heaps: Option<u32>,

    /// The cases of one chunk of the memory of the table of the native objects of the
    /// realization of Metal (the boundary's own table is flat and takes no chunk): its capacity
    /// and its ranks are fixed at the opening, its memory made chunk by chunk, the first at the
    /// opening, the next ones by the creation that needs one, off the image. A value past the
    /// capacity makes one chunk for the whole table.
    #[reflect(range(TABLE_CHUNK_SLOTS_LOWEST..=TABLE_CHUNK_SLOTS_HIGHEST), unit = "count(cases)")]
    #[setting(default = 1_024, machine = none,
              origin = "reasoning: a chunk of a thousand cases costs a few tens of kilobytes and one allocation per thousand creations, which make a thousand already; to_measure: the time of the opening of a device and of its closing",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the directory of the chunks is made at the opening"))]
    pub table_chunk_slots: u32,
}

/// `value`, the value of `setting`, when it is inside `range`, the bounds of its declaration:
/// a value the registry gives is inside already; one a code fills by hand without it is
/// refused, never brought back in silence.
pub(crate) fn within<T: Copy + PartialOrd + Into<u64>>(
    setting: SettingRef,
    range: RangeInclusive<T>,
    value: T,
) -> Result<T, GpuError> {
    if range.contains(&value) {
        return Ok(value);
    }
    Err(GpuError::SettingOutOfRange {
        key: setting.name(),
        value: value.into(),
        lowest: (*range.start()).into(),
        highest: (*range.end()).into(),
    })
}

/// `value`, a setting that may be left empty, checked as `within` does when it is set; the
/// output of its rule, `rule`, brought inside `range` when it is empty.
fn set_or_rule<T: Copy + Ord + Into<u64>>(
    setting: SettingRef,
    range: RangeInclusive<T>,
    value: Option<T>,
    rule: impl FnOnce() -> T,
) -> Result<T, GpuError> {
    match value {
        Some(value) => within(setting, range, value),
        None => Ok(rule().clamp(*range.start(), *range.end())),
    }
}

/// The blocks smaller than the largest every kind of memory opens before it, from a first block
/// of `first` bytes doubled up to `largest`.
fn small_blocks(first: u64, largest: u64) -> u32 {
    let doublings = core::iter::successors(Some(first), |bytes| bytes.checked_mul(GROWTH))
        .take_while(|bytes| *bytes < largest);
    t3dd_base::saturated_u32(doublings.count().saturating_mul(MemoryKind::ALL.len()))
}

/// `gpu.heap.dedicated_min_bytes` applied: `value`, or, when it is empty, the share
/// `permille` (`gpu.heap.dedicated_min_permille`) of a block of `block_bytes`, brought inside
/// the bounds.
///
/// # Errors
///
/// `gpu.setting_out_of_range` for a value or a share outside the bounds of its declaration.
pub(crate) fn dedicated_min_rule(
    value: Option<u64>,
    permille: u32,
    block_bytes: u64,
) -> Result<u64, GpuError> {
    let permille = within(
        GpuHeapSettings::DEDICATED_MIN_PERMILLE,
        GpuHeapSettings::DEDICATED_MIN_PERMILLE_RANGE,
        permille,
    )?;
    set_or_rule(
        GpuHeapSettings::DEDICATED_MIN_BYTES,
        GpuHeapSettings::DEDICATED_MIN_BYTES_RANGE,
        value,
        || block_bytes.saturating_mul(u64::from(permille)) / PERMILLE,
    )
}

/// What the memory of a device opens with: the values of its settings, taken once by the
/// module, a rule left empty. The realization reads them at its opening through `sizes`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ObjectOptions {
    /// `gpu.images_in_flight_capacity`.
    pub flight: GpuFlightSettings,
    /// `gpu.table.*`.
    pub table: GpuTableSettings,
    /// `gpu.heap.*`.
    pub heap: GpuHeapSettings,
    /// `gpu.upload.*`.
    pub upload: GpuUploadSettings,
    /// `gpu.retire.capacity`.
    pub retire: GpuRetireSettings,
    /// `gpu.bind.neutral_buffer_bytes`.
    pub bind: GpuBindSettings,
    /// `gpu.memory.*`.
    pub memory: GpuMemorySettings,
    /// `gpu.objects.*`.
    pub objects: GpuHandleSettings,
}

/// The sizes of the tables the card bounds that its limit brought down: the size asked, by
/// the setting or by its rule, `None` where the limit did not take it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CardLimited {
    /// The cases of the resource table asked.
    pub resource_slots: Option<u32>,
    /// The cases of the sampler table asked.
    pub sampler_slots: Option<u32>,
}

/// The sizes a device opens with, every rule applied: the same for the layer and its
/// realization.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ObjectSizes {
    /// The images in flight.
    pub images_in_flight: u32,
    /// The cases of the resource table, at most the limit of the card.
    pub resource_slots: u32,
    /// The cases of the sampler table, at most the limit of the card.
    pub sampler_slots: u32,
    /// The sizes the limit of the card brought down, and what was asked.
    pub card_limited: CardLimited,
    /// The bytes of the largest block of the device's heaps.
    pub block_bytes: u64,
    /// The bytes of the first block of a kind of memory: those of the largest when
    /// `gpu.heap.block_bytes` is set, every block of one size.
    pub first_block_bytes: u64,
    /// From this size on, a resource has an allocation of its own.
    pub dedicated_min_bytes: u64,
    /// The bytes of one region of the upload ring at the opening.
    pub upload_bytes_per_image: u64,
    /// The share of a region, in thousandths, past which the ring grows.
    pub upload_grow_permille: u32,
    /// The background regions of the upload ring, after its image regions.
    pub upload_background_regions: u32,
    /// The requests of the queue of retirements.
    pub retire_capacity: u32,
    /// The bytes of the neutral buffer.
    pub neutral_buffer_bytes: u32,
    /// The buffers.
    pub max_buffers: u32,
    /// The textures.
    pub max_textures: u32,
    /// The pipelines.
    pub max_pipelines: u32,
    /// The acceleration structures.
    pub max_accels: u32,
    /// The heaps.
    pub max_heaps: u32,
}

impl ObjectOptions {
    /// The cases of one chunk of the table of the native objects of a realization,
    /// `gpu.objects.table_chunk_slots`, checked against its range: what the realization of Metal
    /// makes its own table with at the opening.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the bounds of its declaration: only
    /// a code that fills these options by hand, without the registry, can give one.
    pub fn table_chunk_slots(&self) -> Result<NonZeroUsize, GpuError> {
        let slots = within(
            GpuHandleSettings::TABLE_CHUNK_SLOTS,
            GpuHandleSettings::TABLE_CHUNK_SLOTS_RANGE,
            self.objects.table_chunk_slots,
        )?;
        // A count of the declared bounds fits a `usize` and is never zero; a target where it
        // does not is refused as out of range, never brought to another count in silence.
        usize::try_from(slots)
            .ok()
            .and_then(NonZeroUsize::new)
            .ok_or(GpuError::SettingOutOfRange {
                key: GpuHandleSettings::TABLE_CHUNK_SLOTS.name(),
                value: u64::from(slots),
                lowest: u64::from(TABLE_CHUNK_SLOTS_LOWEST),
                highest: u64::from(TABLE_CHUNK_SLOTS_HIGHEST),
            })
    }

    /// The sizes on `profile`: each setting left empty takes its rule on the budget listed,
    /// the limits and the size of one descriptor, brought inside the bounds of the setting; a
    /// value set is kept as it is. Last, a table the card bounds is brought down to the limit
    /// of the profile, under the lowest bound of its setting if need be, and `card_limited`
    /// says what was asked. Off the frame, once per opening.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the bounds of its declaration: only
    /// a code that fills these options by hand, without the registry, can give one.
    pub fn sizes(&self, profile: &CapabilityProfile) -> Result<ObjectSizes, GpuError> {
        let budget = profile.memory.budget_bytes;
        let limits = &profile.limits;
        let images = within(
            GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY,
            GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_RANGE,
            self.flight.images_in_flight_capacity,
        )?;
        let table = &self.table;
        let table_permille = within(
            GpuTableSettings::MEMORY_PERMILLE,
            GpuTableSettings::MEMORY_PERMILLE_RANGE,
            table.memory_permille,
        )?;
        let resource_slots_asked = set_or_rule(
            GpuTableSettings::RESOURCE_SLOTS,
            GpuTableSettings::RESOURCE_SLOTS_RANGE,
            table.resource_slots,
            // The smaller of the limit of the card and the share of the budget: what the rule
            // gives is never a size the card brought down.
            || {
                let descriptor = u64::from(limits.descriptor_bytes);
                let share = budget / PERMILLE * u64::from(table_permille);
                share
                    .checked_div(descriptor)
                    .and_then(|slots| u32::try_from(slots).ok())
                    .map_or(limits.resource_slots, |slots| {
                        slots.min(limits.resource_slots)
                    })
            },
        )?;
        let sampler_ceiling = within(
            GpuTableSettings::SAMPLER_SLOTS_CEILING,
            GpuTableSettings::SAMPLER_SLOTS_CEILING_RANGE,
            table.sampler_slots_ceiling,
        )?;
        let sampler_slots_asked = set_or_rule(
            GpuTableSettings::SAMPLER_SLOTS,
            GpuTableSettings::SAMPLER_SLOTS_RANGE,
            table.sampler_slots,
            || limits.sampler_slots.min(sampler_ceiling),
        )?;
        let heap = &self.heap;
        let blocks_per_budget = within(
            GpuHeapSettings::BLOCKS_PER_BUDGET,
            GpuHeapSettings::BLOCKS_PER_BUDGET_RANGE,
            heap.blocks_per_budget,
        )?;
        let block_ceiling = within(
            GpuHeapSettings::BLOCK_BYTES_CEILING,
            GpuHeapSettings::BLOCK_BYTES_CEILING_RANGE,
            heap.block_bytes_ceiling,
        )?;
        let block_bytes = set_or_rule(
            GpuHeapSettings::BLOCK_BYTES,
            GpuHeapSettings::BLOCK_BYTES_RANGE,
            heap.block_bytes,
            || {
                let share = budget / u64::from(blocks_per_budget);
                crate::settings::tape::power_of_two_at_most(share.min(block_ceiling))
            },
        )?;
        let first_block = within(
            GpuHeapSettings::FIRST_BLOCK_BYTES,
            GpuHeapSettings::FIRST_BLOCK_BYTES_RANGE,
            heap.first_block_bytes,
        )?;
        let first_block_bytes = match heap.block_bytes {
            Some(_) => block_bytes,
            None => first_block.min(block_bytes),
        };
        let dedicated_min_bytes = dedicated_min_rule(
            heap.dedicated_min_bytes,
            heap.dedicated_min_permille,
            block_bytes,
        )?;
        let upload_permille = within(
            GpuUploadSettings::MEMORY_PERMILLE,
            GpuUploadSettings::MEMORY_PERMILLE_RANGE,
            self.upload.memory_permille,
        )?;
        let upload_ceiling = within(
            GpuUploadSettings::BYTES_PER_IMAGE_CEILING,
            GpuUploadSettings::BYTES_PER_IMAGE_CEILING_RANGE,
            self.upload.bytes_per_image_ceiling,
        )?;
        let upload_bytes_per_image = set_or_rule(
            GpuUploadSettings::BYTES_PER_IMAGE,
            GpuUploadSettings::BYTES_PER_IMAGE_RANGE,
            self.upload.bytes_per_image,
            || {
                let share = budget / PERMILLE * u64::from(upload_permille) / u64::from(images);
                share.min(upload_ceiling)
            },
        )?;
        // Last, the limits of the card, under the lowest bound of a setting if need be.
        let resource_slots = resource_slots_asked.min(limits.resource_slots);
        let sampler_slots = sampler_slots_asked.min(limits.sampler_slots);
        let limited = |asked: u32, kept: u32| (kept < asked).then_some(asked);
        let objects = &self.objects;
        // The largest blocks the budget holds, and, per kind of memory, the smaller ones before
        // them.
        let heaps_rule = t3dd_base::saturated_u32_of(budget / block_bytes)
            .saturating_add(small_blocks(first_block_bytes, block_bytes));
        Ok(ObjectSizes {
            images_in_flight: images,
            resource_slots,
            sampler_slots,
            card_limited: CardLimited {
                resource_slots: limited(resource_slots_asked, resource_slots),
                sampler_slots: limited(sampler_slots_asked, sampler_slots),
            },
            block_bytes,
            first_block_bytes,
            dedicated_min_bytes,
            upload_bytes_per_image,
            upload_grow_permille: within(
                GpuUploadSettings::GROW_PERMILLE,
                GpuUploadSettings::GROW_PERMILLE_RANGE,
                self.upload.grow_permille,
            )?,
            upload_background_regions: within(
                GpuUploadSettings::BACKGROUND_REGIONS,
                GpuUploadSettings::BACKGROUND_REGIONS_RANGE,
                self.upload.background_regions,
            )?,
            retire_capacity: within(
                GpuRetireSettings::CAPACITY,
                GpuRetireSettings::CAPACITY_RANGE,
                self.retire.capacity,
            )?,
            neutral_buffer_bytes: within(
                GpuBindSettings::NEUTRAL_BUFFER_BYTES,
                GpuBindSettings::NEUTRAL_BUFFER_BYTES_RANGE,
                self.bind.neutral_buffer_bytes,
            )?,
            max_buffers: set_or_rule(
                GpuHandleSettings::MAX_BUFFERS,
                GpuHandleSettings::MAX_BUFFERS_RANGE,
                objects.max_buffers,
                || resource_slots,
            )?,
            max_textures: set_or_rule(
                GpuHandleSettings::MAX_TEXTURES,
                GpuHandleSettings::MAX_TEXTURES_RANGE,
                objects.max_textures,
                || resource_slots,
            )?,
            max_pipelines: within(
                GpuHandleSettings::MAX_PIPELINES,
                GpuHandleSettings::MAX_PIPELINES_RANGE,
                objects.max_pipelines,
            )?,
            max_accels: within(
                GpuHandleSettings::MAX_ACCELS,
                GpuHandleSettings::MAX_ACCELS_RANGE,
                objects.max_accels,
            )?,
            max_heaps: set_or_rule(
                GpuHandleSettings::MAX_HEAPS,
                GpuHandleSettings::MAX_HEAPS_RANGE,
                objects.max_heaps,
                || heaps_rule,
            )?,
        })
    }
}

#[cfg(test)]
mod tests;
