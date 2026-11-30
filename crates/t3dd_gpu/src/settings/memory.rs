//! The settings of the memory of a device: its tables of binding, its heaps, its upload ring,
//! its queue of retirements, its handles and the thresholds of its pressure. Each default and
//! each bound is written once, here. A setting left empty takes its rule, applied once at the
//! opening on the profile of the adapter (its budget as listed, its limits, the size of one
//! of its descriptors): `ObjectOptions::sizes` is that one place, which the layer and every
//! realization read alike.

use t3dd_reflect::Reflect;
use t3dd_settings::{CombinationError, SettingSetValue, Settings};

use crate::model::capability::CapabilityProfile;

/// Fixed (math): the thousandths of a whole, the unit of every share `…_permille`.
const PERMILLE: u64 = 1_000;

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
pub(crate) const SAMPLER_SLOTS_LOWEST: u32 = 16;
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

    /// The cases of the sampler table. Empty: the rule, the device's limit, applied at the
    /// opening.
    #[reflect(range(SAMPLER_SLOTS_LOWEST..=SAMPLER_SLOTS_HIGHEST), unit = "count(slots)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule, the limit read, applied at the opening",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the table is made at the opening and never grows"))]
    pub sampler_slots: Option<u32>,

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
    /// The size of a block of a heap. Empty: the rule, the budget ÷ `gpu.heap.blocks_per_budget`
    /// rounded down to a power of two, within the bounds, applied at the opening.
    #[reflect(range(BLOCK_BYTES_LOWEST..=BLOCK_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = None, machine = none,
              origin = "to_measure: B-GPU-5; empty is the rule on the budget read, applied at the opening",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the blocks are cut at the opening"))]
    pub block_bytes: Option<u64>,

    /// The blocks the budget is cut in, by the rule of `gpu.heap.block_bytes`.
    #[reflect(range(BLOCKS_PER_BUDGET_LOWEST..=BLOCKS_PER_BUDGET_HIGHEST), unit = "count(blocks)")]
    #[setting(default = BLOCKS_PER_BUDGET_DEFAULT, machine = none,
              origin = "to_measure: B-GPU-5",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the blocks are cut at the opening"))]
    pub blocks_per_budget: u32,

    /// From this size on, a resource has an allocation of its own. Empty: the rule, the block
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

/// The settings `gpu.upload.*`: the ring the processor writes small data through.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.upload_settings", version = 1, default)]
#[settings(domain = "gpu.upload", group = none)]
pub struct GpuUploadSettings {
    /// The region of the upload ring of one image in flight. Empty: the rule, the budget ×
    /// `gpu.upload.memory_permille` ÷ `gpu.images_in_flight_capacity`, applied at the opening.
    #[reflect(range(UPLOAD_BYTES_LOWEST..=UPLOAD_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule on the budget read, applied at the opening",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(resource("upload_ring"), reason = "the ring is reserved for its regions"))]
    pub bytes_per_image: Option<u64>,

    /// The share of the budget the upload ring may take, in thousandths.
    #[reflect(range(UPLOAD_PERMILLE_LOWEST..=UPLOAD_PERMILLE_HIGHEST), unit = "count(permille)")]
    #[setting(default = 8, machine = none,
              origin = "to_measure: bench/gpu-enregistrement",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(resource("upload_ring"), reason = "the ring is reserved for its regions"))]
    pub memory_permille: u32,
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
const NEUTRAL_BUFFER_IN_CAUSE: &[&str] = &["gpu.bind.neutral_buffer_bytes"];

/// The check of `gpu.bind.neutral_buffer_bytes`: a multiple of its step.
fn neutral_buffer_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let value = set.read(GpuBindSettings::NEUTRAL_BUFFER_BYTES.field);
    match value.as_unsigned() {
        Some(bytes) if !bytes.is_multiple_of(u64::from(NEUTRAL_BUFFER_STEP)) => {
            Err(CombinationError {
                settings: NEUTRAL_BUFFER_IN_CAUSE,
                reason: "gpu.bind.neutral_buffer_bytes is a multiple of 16",
            })
        }
        _ => Ok(()),
    }
}

/// Setting bound (gpu.memory.*): the least share of the budget a threshold sits at.
pub(crate) const PRESSURE_PERMILLE_LOWEST: u32 = 100;
/// Setting bound (gpu.memory.*): the whole budget.
pub(crate) const PRESSURE_PERMILLE_HIGHEST: u32 = 1_000;

/// The settings `gpu.memory.*`: the two thresholds of the pressure.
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
}

/// The settings the order of the thresholds refuses.
const THRESHOLDS_IN_CAUSE: &[&str] = &[
    "gpu.memory.warning_permille",
    "gpu.memory.critical_permille",
];

/// The check of the thresholds: the warning comes no later than the critical one.
fn thresholds_ordered(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let warning = set
        .read(GpuMemorySettings::WARNING_PERMILLE.field)
        .as_unsigned();
    let critical = set
        .read(GpuMemorySettings::CRITICAL_PERMILLE.field)
        .as_unsigned();
    match (warning, critical) {
        (Some(warning), Some(critical)) if warning > critical => Err(CombinationError {
            settings: THRESHOLDS_IN_CAUSE,
            reason: "gpu.memory.warning_permille is at most gpu.memory.critical_permille",
        }),
        _ => Ok(()),
    }
}

/// Setting bound (gpu.objects.*): the fewest objects of one kind.
pub(crate) const OBJECTS_LOWEST: u32 = 64;
/// Setting bound (gpu.objects.*): the most objects of one kind.
pub(crate) const OBJECTS_HIGHEST: u32 = 16_777_216;
/// Setting default (gpu.objects.*): the pipelines and the acceleration structures; a whole
/// game counts a few thousands of each.
pub const OBJECTS_PIPELINES_AND_ACCELS: u32 = 65_536;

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
    /// `gpu.heap.block_bytes`.
    #[reflect(range(OBJECTS_LOWEST..=OBJECTS_HIGHEST), unit = "count(objects)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the budget read divided by the block, applied at the opening",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the tables of handles are reserved at the opening"))]
    pub max_heaps: Option<u32>,
}

/// `gpu.heap.dedicated_min_bytes` applied: `value`, or, when it is empty, the share
/// `permille` of a block of `block_bytes`, within the bounds.
pub(crate) fn dedicated_min_rule(value: Option<u64>, permille: u32, block_bytes: u64) -> u64 {
    value
        .unwrap_or(block_bytes.saturating_mul(u64::from(permille)) / PERMILLE)
        .clamp(DEDICATED_MIN_LOWEST, DEDICATED_MIN_HIGHEST)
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

/// The sizes a device opens with, every rule applied: the same for the layer and its
/// realization.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ObjectSizes {
    /// The images in flight.
    pub images_in_flight: u32,
    /// The cases of the resource table.
    pub resource_slots: u32,
    /// The cases of the sampler table.
    pub sampler_slots: u32,
    /// The bytes of a block of the device's heaps.
    pub block_bytes: u64,
    /// From this size on, a resource has an allocation of its own.
    pub dedicated_min_bytes: u64,
    /// The bytes of one region of the upload ring.
    pub upload_bytes_per_image: u64,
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
    /// The sizes on `profile`: each setting left empty takes its rule on the budget listed,
    /// the limits and the size of one descriptor. Off the frame, once per opening.
    pub fn sizes(&self, profile: &CapabilityProfile) -> ObjectSizes {
        let budget = profile.memory.budget_bytes;
        let images = self
            .flight
            .images_in_flight_capacity
            .clamp(IMAGES_IN_FLIGHT_LOWEST, IMAGES_IN_FLIGHT_HIGHEST);
        let resource_slots = self
            .table
            .resource_slots
            .unwrap_or_else(|| {
                let limit = profile.limits.resource_slots;
                let descriptor = u64::from(profile.limits.descriptor_bytes);
                if descriptor == 0 {
                    return limit;
                }
                let share = budget / PERMILLE * u64::from(self.table.memory_permille) / descriptor;
                limit.min(u32::try_from(share).unwrap_or(u32::MAX))
            })
            .clamp(RESOURCE_SLOTS_LOWEST, RESOURCE_SLOTS_HIGHEST);
        let sampler_slots = self
            .table
            .sampler_slots
            .unwrap_or(profile.limits.sampler_slots)
            .clamp(SAMPLER_SLOTS_LOWEST, SAMPLER_SLOTS_HIGHEST);
        let block_bytes = self
            .heap
            .block_bytes
            .unwrap_or_else(|| {
                let share = budget / u64::from(self.heap.blocks_per_budget.max(1));
                share.checked_ilog2().map_or(0, |power| 1 << power)
            })
            .clamp(BLOCK_BYTES_LOWEST, BLOCK_BYTES_HIGHEST);
        let dedicated_min_bytes = dedicated_min_rule(
            self.heap.dedicated_min_bytes,
            self.heap.dedicated_min_permille,
            block_bytes,
        );
        let upload_bytes_per_image = self
            .upload
            .bytes_per_image
            .unwrap_or(
                budget / PERMILLE * u64::from(self.upload.memory_permille) / u64::from(images),
            )
            .clamp(UPLOAD_BYTES_LOWEST, UPLOAD_BYTES_HIGHEST);
        let objects = |value: Option<u32>, rule: u32| {
            value.unwrap_or(rule).clamp(OBJECTS_LOWEST, OBJECTS_HIGHEST)
        };
        let heaps_rule = u32::try_from(budget / block_bytes).unwrap_or(u32::MAX);
        ObjectSizes {
            images_in_flight: images,
            resource_slots,
            sampler_slots,
            block_bytes,
            dedicated_min_bytes,
            upload_bytes_per_image,
            retire_capacity: self
                .retire
                .capacity
                .clamp(RETIRE_CAPACITY_LOWEST, RETIRE_CAPACITY_HIGHEST),
            neutral_buffer_bytes: self
                .bind
                .neutral_buffer_bytes
                .clamp(NEUTRAL_BUFFER_LOWEST, NEUTRAL_BUFFER_HIGHEST),
            max_buffers: objects(self.objects.max_buffers, resource_slots),
            max_textures: objects(self.objects.max_textures, resource_slots),
            max_pipelines: self
                .objects
                .max_pipelines
                .clamp(OBJECTS_LOWEST, OBJECTS_HIGHEST),
            max_accels: self
                .objects
                .max_accels
                .clamp(OBJECTS_LOWEST, OBJECTS_HIGHEST),
            max_heaps: objects(self.objects.max_heaps, heaps_rule),
        }
    }
}

#[cfg(test)]
mod tests;
