//! The helpers the tests of the crate share, in one source (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md` §14): included
//! by `#[path]` by the tests of `src/` (as `crate::common`) and by the test binary of the surface.
//! Every name it uses is one its parent module has in scope, so that both includers compile it the
//! same way. The bound of the waits, which the test binary of the buttons of a window shares too, is
//! in `tests/fault_delay.rs`, included here and its name given on; what a test says without an
//! adapter at the floor, in `t3dd_gpu` (`src/conformance/no_adapter.rs`), likewise.

use core::num::NonZeroUsize;
use core::time::Duration;

use super::{AdapterInfo, ApiPath, FloorVerdict, OpenOptions, PoolSizes, adapters};

#[path = "fault_delay.rs"]
mod fault_delay;
pub(crate) use fault_delay::FAULT_DELAY;

/// What a test of a device says without an adapter at the floor, written once with the suite of
/// `t3dd_gpu`, included by path: the bridge does not depend on that crate.
#[path = "../../t3dd_gpu/src/conformance/no_adapter.rs"]
mod no_adapter;
pub(crate) use no_adapter::NO_ADAPTER_AT_THE_FLOOR;

/// The native queues of a device of the tests: two, so that a test may wait across queues.
const QUEUES: NonZeroUsize = match NonZeroUsize::new(2) {
    Some(queues) => queues,
    None => NonZeroUsize::MIN,
};

/// The snapshots of the epochs of a device of the tests.
const SNAPSHOTS: NonZeroUsize = match NonZeroUsize::new(8) {
    Some(snapshots) => snapshots,
    None => NonZeroUsize::MIN,
};

/// The reservoirs of command pools of a device of the tests: one spare pool and one background
/// pool per queue at the start, each reservoir growing to twice that; at most 64 pools alive per
/// queue, a value of the tests above what any of them makes, not the default of
/// `gpu.pools.max_per_queue`, which the engine declares and this crate does not see.
pub(crate) const POOLS: PoolSizes = PoolSizes {
    spare: NonZeroUsize::MIN,
    background: NonZeroUsize::MIN,
    max_growth_factor: match NonZeroUsize::new(2) {
        Some(factor) => factor,
        None => NonZeroUsize::MIN,
    },
    max_per_queue: match NonZeroUsize::new(64) {
        Some(bound) => bound,
        None => NonZeroUsize::MIN,
    },
};

/// The buffers a device of the tests holds at once: a value of the tests, not the default of
/// `gpu.objects.max_buffers`, which the engine declares and this crate does not see.
const MAX_BUFFERS: usize = 32;

/// The textures a device of the tests holds at once: a value of the tests, not the default of
/// `gpu.objects.max_textures`, which the engine declares and this crate does not see.
const MAX_TEXTURES: usize = 16;

/// The heaps a device of the tests holds at once: a value of the tests, not the default of
/// `gpu.objects.max_heaps`, which the engine declares and this crate does not see.
const MAX_HEAPS: usize = 16;

/// The cases of the table of resources of a device of the tests: a value of the tests, not the
/// default of `gpu.table.resource_slots`, which the engine declares and this crate does not see.
const TABLE_CASES: usize = 16;

/// The cases of the table of samplers of a device of the tests: a value of the tests, not the
/// default of `gpu.table.sampler_slots`, which the engine declares and this crate does not see.
const SAMPLER_CASES: usize = 16;

/// The readback slots of the ring of the opening of a device of the tests: a value of the tests,
/// not the count `t3dd_gpu` gives.
const READBACK_SLOTS: usize = 4;

/// The bytes of each readback slot of a device of the tests: a value of the tests, not the size
/// `t3dd_gpu` gives.
const READBACK_SLOT_BYTES: u64 = 256;

/// The bytes of the neutral buffer of a device of the tests: a value of the tests, not the default
/// of `gpu.bind.neutral_buffer_bytes`, which the engine declares and this crate does not see.
const NEUTRAL_BUFFER_BYTES: u64 = 1 << 16;

/// The rings of readback slots of a device of the tests: a value of the tests, not the default of
/// `gpu.readback.max_rings`, which the engine declares and this crate does not see.
const MAX_RINGS: usize = 64;

/// The sleep of the destruction of a device of the tests between two reads of the notifications in
/// flight: a value of the tests, not the default of `gpu.device.metal_close_step_us`, which the
/// engine declares and this crate does not see.
const CLOSE_STEP: Duration = Duration::from_millis(1);

/// What a device of the tests reserves, on the path `api`.
pub(crate) fn options(api: ApiPath) -> OpenOptions {
    OpenOptions {
        api,
        queues: QUEUES,
        max_buffers: MAX_BUFFERS,
        max_textures: MAX_TEXTURES,
        max_pipelines: 0,
        max_accels: 0,
        max_heaps: MAX_HEAPS,
        close_wait: FAULT_DELAY,
        close_step: CLOSE_STEP,
        snapshots: SNAPSHOTS,
        table_cases: TABLE_CASES,
        sampler_cases: SAMPLER_CASES,
        neutral_buffer_bytes: NEUTRAL_BUFFER_BYTES,
        readback_slots: READBACK_SLOTS,
        max_rings: MAX_RINGS,
        readback_slot_bytes: READBACK_SLOT_BYTES,
        pools: POOLS,
    }
}

/// The adapter of the machine that meets the floor, if any: on a machine without one (a virtual
/// machine, a Mac below the floor), a test of a device is skipped, never failed.
pub(crate) fn floor_adapter() -> Option<AdapterInfo> {
    adapters()
        .into_iter()
        .find(|adapter| adapter.floor == FloorVerdict::Meets)
}

/// The paths of the machine, each with the identity of its adapter: Metal 3 always, Metal 4 where
/// the adapter takes it; none, said, without an adapter at the floor.
pub(crate) fn paths() -> Vec<(u64, ApiPath)> {
    let Some(adapter) = floor_adapter() else {
        eprintln!("skipped: {NO_ADAPTER_AT_THE_FLOOR}");
        return Vec::new();
    };
    let mut paths = vec![(adapter.registry_id, ApiPath::Metal3)];
    if adapter.metal4 {
        paths.push((adapter.registry_id, ApiPath::Metal4));
    }
    paths
}

/// Counts what `act` allocates on this thread (`allocation-counter` sees the allocations of the
/// thread that measures, and of it alone), and gives what `act` gave.
pub(crate) fn allocations<R>(act: impl FnOnce() -> R) -> (u64, R) {
    let mut result = None;
    let counted = allocation_counter::measure(|| result = Some(act()));
    match result {
        Some(result) => (counted.count_total, result),
        None => panic!("the measure runs what it measures"),
    }
}
