//! The counting allocator of criterion C-2: installed in a test program of its own, it sees
//! every allocation of the process. One test only, so that no other test allocates while
//! its window is open.

use std::process::ExitCode;

use t3dd_base::test_support::Outcome;

use t3dd_alloc::counting::AllocationWindow;
use t3dd_alloc::{
    ArenaPolicy, ArenaRetention, FrameBuffer, MemoryPressure, Pool, PoolLayout, PoolLimits,
    PoolOverflow, WorkerArena, account_events, declare_account, pressure, trim_requested_epoch,
};
use t3dd_base::NanoDuration;

/// The `main` of the programs whose windows count every allocation, included by path: the standard
/// harness allocates on its own thread while a test runs.
#[path = "../../t3dd_base/tests/common/window_tests.rs"]
mod window_tests;

t3dd_alloc::install_counting_allocator!();

/// Runs the test of the program on the main thread, as the arguments choose it.
fn main() -> ExitCode {
    window_tests::run_window_tests(&[(
        "a_warm_frame_allocates_nothing_and_moves_no_counter",
        || {
            if let Err(error) = a_warm_frame_allocates_nothing_and_moves_no_counter() {
                panic!("{error}");
            }
        },
    )])
}

fn a_warm_frame_allocates_nothing_and_moves_no_counter() -> Outcome {
    let account = declare_account("test.counting.frame")?;
    let policy = ArenaPolicy {
        retention: ArenaRetention::Keep,
        high_water_window: NanoDuration(u64::MAX),
        prefault: true,
        page_bytes: 4096,
    };
    let mut arena = WorkerArena::with_policy(account, 64 << 10, policy);
    let limits = PoolLimits {
        layout: PoolLayout::Blocks,
        slots_per_block: 1024,
        initial_blocks: 2,
        max_blocks: 2,
        overflow: PoolOverflow::GrowAndReport,
    };
    let mut pool = Pool::new(account, limits)?;
    let mut buffer = FrameBuffer::new(account, 4096);

    // One frame of work, done once to warm up, then counted.
    let frame =
        |arena: &mut WorkerArena, pool: &mut Pool<[u32; 4]>, buffer: &mut FrameBuffer<u64>| {
            let mut checksum = 0_u64;
            {
                let scratch = arena.lend();
                let mut values = scratch.vec_with_capacity(1000);
                for at in 0..1000_u32 {
                    values.push(at);
                }
                checksum += values.iter().copied().map(u64::from).sum::<u64>();
            }
            let _ = arena.end_stage(None);
            let mut handles = [None; 512];
            for (at, slot) in handles.iter_mut().enumerate() {
                *slot = pool.insert([u32::try_from(at).unwrap_or(0); 4]).ok();
            }
            for handle in handles.into_iter().flatten() {
                checksum += pool.get(handle).map_or(0, |value| u64::from(value[0]));
                let _ = pool.remove(handle);
            }
            for value in 0..4096_u64 {
                buffer.push(value);
            }
            checksum += buffer.iter().sum::<u64>();
            buffer.recycle();
            checksum += u64::from(pressure() == MemoryPressure::Critical) + trim_requested_epoch();
            checksum
        };
    let warm = frame(&mut arena, &mut pool, &mut buffer);

    let events = account_events();
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    let counted = frame(&mut arena, &mut pool, &mut buffer);
    let allocated = window.allocated_bytes();
    assert_eq!(counted, warm);
    assert_eq!(allocated, 0, "a warm frame allocated {allocated} bytes");
    assert_eq!(account_events(), events, "a warm frame moved a tag counter");

    // The window does see an allocation.
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    let kept = std::hint::black_box(vec![1_u8; 4096]);
    assert!(window.allocated_bytes() >= 4096);
    drop(kept);
    Ok(())
}
