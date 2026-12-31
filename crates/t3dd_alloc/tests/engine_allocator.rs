//! A program on the engine's allocator: installed by its one line, read back by
//! `memory.info`; and the trim of what owners keep, the footprint of the process read
//! before and after by the system's own tool under macOS.

use t3dd_alloc::{
    AllocatorChoice, ArenaPolicy, ArenaRetention, FrameBuffer, InstalledAllocator, Pool,
    PoolLayout, PoolLimits, PoolOverflow, TrimReport, TrimScope, WorkerArena, allocator_info,
    declare_account, memory_status, read_machine_memory_facts,
};
use t3dd_base::{HasErrorCode, MIB, NanoDuration};

t3dd_alloc::install_engine_allocator!(auto);

use t3dd_base::test_support::Outcome;

/// A block above the largest object mimalloc serves from its pages: it counts it among its
/// huge blocks.
const HUGE_BLOCK_BYTES: usize = 64 << 20;

/// What mimalloc's statistics count of its huge blocks, in bytes, since the start: `None`
/// where they are not read (version 2, or a target without the readings). Statistics that
/// are read and do not say it fail the test: their form changed.
fn mimalloc_huge_bytes() -> Option<u64> {
    let json = allocator_info(InstalledAllocator::Mimalloc3).stats_json?;
    let total = json
        .split_once("\"malloc_huge\": { \"total\": ")
        .and_then(|(_, after)| after.split(',').next())
        .and_then(|total| total.trim().parse().ok());
    assert!(total.is_some(), "no total of huge blocks in {json}");
    total
}

#[test]
fn the_installed_allocator_is_the_one_chosen() {
    // Said by the constant of the line; the first one said stays, one allocator per process.
    t3dd_alloc::say_installed_choice(ENGINE_ALLOCATOR);
    t3dd_alloc::say_installed_choice(AllocatorChoice::System);
    assert_eq!(t3dd_alloc::installed_choice(), AllocatorChoice::Auto);
    let Some(installed) = AllocatorChoice::Auto.resolve_for_this_target() else {
        panic!("`auto` has a build on every target");
    };
    let info = allocator_info(installed);
    assert_eq!(info.installed, installed);
    let major = info
        .version
        .map(|version| version / t3dd_alloc::allocator::MIMALLOC_VERSION_MAJOR_UNIT);
    // Where this build does not read mimalloc, it runs all the same, its readings said
    // unavailable by their code.
    let built = t3dd_alloc::allocator::MIMALLOC_READINGS_BUILT;
    let absence = info.readings_unavailable.map(|said| said.code());
    let (expected_major, expected_absence) = match installed {
        InstalledAllocator::Mimalloc3 if built => (Some(3), None),
        InstalledAllocator::Mimalloc2 if built => (Some(2), None),
        InstalledAllocator::Mimalloc3 | InstalledAllocator::Mimalloc2 => (
            None,
            Some(t3dd_alloc::codes::ALLOCATOR_READINGS_UNAVAILABLE),
        ),
        InstalledAllocator::System => (None, None),
    };
    assert_eq!(
        (major, absence),
        (expected_major, expected_absence),
        "{info:?}"
    );
    // Which allocator serves, seen by what it does: a huge block moves mimalloc's own
    // statistics only when mimalloc serves it. Where they are not read (version 2, or a
    // target without the readings), this part cannot conclude, and says so.
    let before = mimalloc_huge_bytes();
    let huge = std::hint::black_box(vec![1_u8; HUGE_BLOCK_BYTES]);
    let after = mimalloc_huge_bytes();
    let huge_bytes = u64::try_from(huge.len()).unwrap_or(u64::MAX);
    let served_by_mimalloc = before
        .zip(after)
        .map(|(before, after)| after.saturating_sub(before) >= huge_bytes);
    match served_by_mimalloc {
        Some(served) => assert_eq!(
            served,
            installed.is_mimalloc(),
            "{installed:?}: mimalloc's huge bytes went from {before:?} to {after:?}"
        ),
        None => {
            eprintln!("mimalloc's statistics are not read here: which allocator serves is not seen")
        }
    }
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
