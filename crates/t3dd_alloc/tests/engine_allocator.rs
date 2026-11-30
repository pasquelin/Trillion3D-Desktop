//! A program on the engine's allocator: installed by its one line, read back by
//! `memory.info`; and the trim of what owners keep, the footprint of the process read
//! before and after by the system's own tool under macOS.

use std::error::Error;

use t3dd_alloc::{
    AllocatorChoice, ArenaPolicy, ArenaRetention, FrameBuffer, InstalledAllocator, Pool,
    PoolLayout, PoolLimits, PoolOverflow, TrimReport, TrimScope, WorkerArena, allocator_info,
    declare_account, memory_status, read_machine_memory_facts,
};
use t3dd_base::{MIB, NanoDuration};

t3dd_alloc::install_engine_allocator!(auto);

type Outcome = Result<(), Box<dyn Error>>;

#[test]
fn the_installed_allocator_is_the_one_chosen() {
    let installed = AllocatorChoice::Auto.resolve_for_this_target();
    let info = allocator_info(installed);
    assert_eq!(info.installed, installed);
    let major = info
        .version
        .map(|version| version / t3dd_alloc::allocator::MIMALLOC_VERSION_MAJOR_UNIT);
    // Where the readings of mimalloc do not build, it runs all the same, its readings said
    // unavailable.
    let readings_here =
        !t3dd_alloc::allocator::MIMALLOC_READINGS_MISSING_SYSTEMS.contains(&std::env::consts::OS);
    let unavailable = Some(t3dd_alloc::allocator::MIMALLOC_READINGS_UNAVAILABLE);
    match installed {
        InstalledAllocator::Mimalloc3 if readings_here => assert_eq!(major, Some(3), "{info:?}"),
        InstalledAllocator::Mimalloc2 if readings_here => assert_eq!(major, Some(2), "{info:?}"),
        InstalledAllocator::Mimalloc3 | InstalledAllocator::Mimalloc2 => {
            assert_eq!(major, None, "{info:?}");
            assert_eq!(info.readings_unavailable, unavailable);
        }
        InstalledAllocator::System => assert_eq!(major, None),
    }
    if installed == InstalledAllocator::System || readings_here {
        assert_eq!(info.readings_unavailable, None, "{info:?}");
    }
    let values: Vec<u64> = (0..100_000).collect();
    assert_eq!(values.iter().sum::<u64>(), 4_999_950_000);
}

/// The footprint of this process, read by the system's tool: the measure the activity
/// monitor shows, which the resident memory misses when memory is given back as reusable.
#[cfg(target_os = "macos")]
fn footprint_bytes() -> Option<u64> {
    let output = std::process::Command::new("/usr/bin/footprint")
        .args(["-f", "bytes", "--noCategories"])
        .arg(std::process::id().to_string())
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    text.lines()
        .find_map(|line| line.trim().strip_prefix("phys_footprint:"))
        .and_then(|rest| rest.trim().trim_end_matches('B').trim().parse().ok())
}

#[test]
fn a_trim_reports_what_owners_gave_back() -> Outcome {
    #[cfg(target_os = "macos")]
    let footprint_before = footprint_bytes();

    let account = declare_account("test.trim.owners")?;
    let policy = ArenaPolicy {
        retention: ArenaRetention::Keep,
        high_water_window: NanoDuration(0),
        prefault: false,
        page_bytes: 4096,
    };
    let mut arena = WorkerArena::with_policy(account, 16 << 10, policy);
    let limits = PoolLimits {
        layout: PoolLayout::Blocks,
        slots_per_block: 4096,
        initial_blocks: 1,
        max_blocks: 1024,
        overflow: PoolOverflow::GrowAndReport,
    };
    let mut pool = Pool::new(account, limits)?;
    let mut buffer = FrameBuffer::new(account, 0);

    // Load: 32 MiB in the arena, 16 MiB of objects in the pool, 16 MiB in the buffer.
    let _ = arena.lend().alloc_slice_fill_copy(32 << 20, 1_u8);
    let _ = arena.end_stage(None);
    let handles: Vec<_> = (0..(1_u32 << 20))
        .map(|at| pool.insert([at; 4]))
        .collect::<Result<_, _>>()
        .map_err(|full| full.to_string())?;
    for value in 0..(2_u64 << 20) {
        buffer.push(value);
    }
    // Free: the pool empties, the buffer recycles, the arena's next stage is small.
    for handle in handles {
        let _ = pool.remove(handle);
    }
    buffer.recycle();
    let _ = arena.lend().alloc(1_u8);
    let _ = arena.end_stage(None);
    let held = account.stats().reserved_bytes;

    // The trim, owner by owner, as each owner's `trim` step does it.
    let scope = TrimScope::All;
    let mut report = TrimReport::new();
    let mut gave_back = 0_u64;
    if scope.covers_arenas() {
        let _ = arena.lend().alloc(1_u8);
        let bytes = u64::try_from(arena.end_stage(Some(scope)).given_back_bytes)?;
        report.record("arena", bytes);
        gave_back += bytes;
    }
    if scope.covers_pools() {
        let bytes = u64::try_from(pool.release_free_blocks())?;
        report.record("pool", bytes);
        gave_back += bytes;
    }
    if scope.covers_buffers() {
        let bytes = u64::try_from(buffer.release_capacity(0))?;
        report.record("buffer", bytes);
        gave_back += bytes;
    }
    assert_eq!(report.total_bytes(), gave_back);
    assert!(gave_back >= 48 * MIB, "{report:?}");
    assert_eq!(account.stats().reserved_bytes, held - gave_back);
    let status = memory_status(&read_machine_memory_facts(
        t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES,
    ));
    assert!(status.resident_bytes.is_some());

    // What the footprint loses next depends on the way memory goes back to the system,
    // which a measure chooses; until then it is read and shown, not held to a threshold.
    #[cfg(target_os = "macos")]
    {
        let footprint_after = footprint_bytes();
        assert!(
            footprint_before.is_some() && footprint_after.is_some(),
            "the footprint is read"
        );
        eprintln!(
            "footprint before {footprint_before:?}, after the trim {footprint_after:?}; given back to the allocator {gave_back}"
        );
    }
    Ok(())
}
