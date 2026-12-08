//! The hot paths of the memory allocate nothing once warm: counted per thread, so that the
//! other tests running meanwhile do not count.

use std::error::Error;

use t3dd_alloc::{
    ArenaPolicy, ArenaRetention, DirectBuffer, DirectBufferPolicy, DirectMinBytes, FrameBuffer,
    HugePages, Pool, PoolLayout, PoolLimits, PoolOverflow, WorkerArena, declare_account, pressure,
    pressure_parts, trim_requested_epoch,
};
use t3dd_base::NanoDuration;

type Outcome = Result<(), Box<dyn Error>>;

/// Counts the allocations `work` makes on this thread.
fn allocations(work: impl FnOnce()) -> u64 {
    allocation_counter::measure(work).count_total
}

#[test]
fn a_task_arena_allocates_nothing_once_warm() -> Outcome {
    let policy = ArenaPolicy {
        retention: ArenaRetention::Keep,
        high_water_window: NanoDuration(u64::MAX),
        prefault: false,
        page_bytes: 4096,
    };
    let mut arena = WorkerArena::with_policy(declare_account("test.hot.arena")?, 4096, policy);
    // One stage warms it: the reset keeps the largest chunk, where the next stage fits.
    stage(&mut arena);
    assert_eq!(allocations(|| stage(&mut arena)), 0);
    assert_eq!(
        allocations(|| {
            let _ = arena.end_stage(None);
        }),
        0
    );
    Ok(())
}

/// One stage of a task's work, of every shape: a vector grown one value at a time, a large
/// slice, many medium values, a small one; then the reset.
fn stage(arena: &mut WorkerArena) {
    {
        let scratch = arena.lend();
        let mut values = scratch.vec();
        for at in 0..50_000_u64 {
            values.push(at);
        }
        let slice = scratch.alloc_slice_fill_copy(10_000, 1_u32);
        for _ in 0..64 {
            std::hint::black_box(scratch.alloc([0_u8; 4096]));
        }
        let one = scratch.alloc([0_u8; 256]);
        std::hint::black_box((&values, slice, one));
    }
    let _ = arena.end_stage(None);
}

#[test]
fn a_high_water_arena_allocates_nothing_over_many_windows() -> Outcome {
    // A window that ends at every stage: each reset weighs a shrink to the recent peak.
    let policy = ArenaPolicy {
        retention: ArenaRetention::HighWater,
        high_water_window: NanoDuration(0),
        prefault: false,
        page_bytes: 4096,
    };
    let mut arena =
        WorkerArena::with_policy(declare_account("test.hot.arena_high_water")?, 4096, policy);
    // Two stages warm it: the first reset keeps the largest chunk, the second sizes the
    // chunk to the peak it read; from then on, each reset finds the chunk already right.
    stage(&mut arena);
    stage(&mut arena);
    let counted = allocations(|| {
        for _ in 0..8 {
            stage(&mut arena);
        }
    });
    assert_eq!(counted, 0);
    Ok(())
}

#[test]
fn a_pool_with_room_allocates_nothing() -> Outcome {
    for layout in [PoolLayout::Blocks, PoolLayout::Flat] {
        let limits = PoolLimits {
            layout,
            slots_per_block: 256,
            initial_blocks: 4,
            max_blocks: 4,
            overflow: PoolOverflow::Refuse,
        };
        let mut pool = Pool::new(declare_account("test.hot.pool")?, limits)?;
        let counted = allocations(|| {
            let mut handles = [None; 1024];
            for (at, slot) in handles.iter_mut().enumerate() {
                *slot = pool.insert(at).ok();
            }
            for handle in handles.iter().flatten() {
                std::hint::black_box(pool.get(*handle));
                if let Some(value) = pool.get_mut(*handle) {
                    *value += 1;
                }
            }
            std::hint::black_box(pool.iter().count());
            for handle in handles.into_iter().flatten() {
                std::hint::black_box(pool.remove(handle));
            }
        });
        assert_eq!(counted, 0, "{layout:?}");
        assert!(pool.is_empty());
    }
    Ok(())
}

#[test]
fn a_frame_buffer_under_its_mark_allocates_nothing() -> Outcome {
    let mut buffer = FrameBuffer::new(declare_account("test.hot.frame_buffer")?, 16);
    for value in 0..10_000_u32 {
        buffer.push(value);
    }
    buffer.recycle();
    let counted = allocations(|| {
        for value in 0..10_000_u32 {
            buffer.push(value);
        }
        std::hint::black_box(buffer.iter().sum::<u32>());
        buffer.recycle();
    });
    assert_eq!(counted, 0);
    Ok(())
}

#[test]
fn reading_the_pressure_and_the_trim_number_allocates_nothing() {
    let counted = allocations(|| {
        for _ in 0..1000 {
            std::hint::black_box((pressure(), pressure_parts(), trim_requested_epoch()));
        }
    });
    assert_eq!(counted, 0);
}

#[test]
fn writing_a_direct_buffer_allocates_nothing() -> Outcome {
    let page =
        t3dd_alloc::read_machine_memory_facts(t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES)
            .page_bytes;
    let policy = DirectBufferPolicy {
        min_bytes: DirectMinBytes::Bytes(0),
        huge_pages: HugePages::Off,
        prefault: true,
        page_bytes: page,
    };
    let mut buffer =
        DirectBuffer::<u32>::with_policy(declare_account("test.hot.direct")?, 1 << 16, &policy)?;
    let counted = allocations(|| {
        for (at, value) in buffer.as_mut_slice().iter_mut().enumerate() {
            *value = u32::try_from(at).unwrap_or(0);
        }
        std::hint::black_box(buffer.as_slice().iter().sum::<u32>());
    });
    assert_eq!(counted, 0);
    Ok(())
}

/// On the Apple systems at the normal level, a reading of the pressure takes the level the
/// system's signal holds (`core.md` amendment 47): nothing allocated. Reading the kernel key
/// instead allocates twice by its typed name, five times by its identifier; either makes this
/// test fail.
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
#[test]
fn a_pressure_reading_on_the_apple_systems_allocates_nothing() -> Outcome {
    let facts =
        t3dd_alloc::read_machine_memory_facts(t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES);
    let values = t3dd_alloc::test_support::desktop_values(facts.page_bytes, facts.allowed_bytes);
    let mut watcher =
        t3dd_alloc::PressureWatcher::new(&values, facts.total_bytes, facts.allowed_bytes)?;
    // At the normal level, whatever the machine's own level now; the post sets the bit of the
    // tests, so that no real event of the machine changes it from then on.
    t3dd_apple_pressure_signal::deliver_for_test(
        t3dd_apple_pressure_signal::SystemPressure::Normal,
    );
    // A first poll, uncounted, so that nothing done once is counted.
    std::hint::black_box(watcher.poll(false));
    const POLLS: u64 = 16;
    let counted = allocations(|| {
        for _ in 0..POLLS {
            std::hint::black_box(watcher.poll(false));
        }
    });
    assert_eq!(counted, 0);
    Ok(())
}
