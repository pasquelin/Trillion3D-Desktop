//! The stop of a device whose watcher waits by slices (`gpu.watch.metal_mode = slices`;
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 221, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6): bounds
//! of time, each `#[ignore]` and played alone, one test at a time, off the load of the suite, by
//! the step `bridge-alloc` of `tools/check.sh`, in the profile `dev`, which has the debug
//! assertions the brake of the boundary needs (the option `hold-on-gpu`).

use core::sync::atomic::Ordering;
use core::time::Duration;
use std::sync::OnceLock;
use std::time::Instant;

use t3dd_gpu::{DeviceOptions, MetalWatchMode, NativeWait, QueueRole, SubmitBackend, WaitOutcome};
use t3dd_metal_bridge as bridge;

use crate::device::MetalDevice;

use super::{metal, never_reached, open, posed_from_another_thread};

/// Fixed (test): the slice of the wait of the watcher while the stop is posed, the highest of
/// `gpu.watch.metal_slice_us`.
const LONG_SLICE_US: u32 = 100_000;
/// Fixed (test): the wait of the closing, `gpu.device.close_wait_ms`, past the slice.
const CLOSE_WAIT_MS: u32 = 150;
/// Fixed (test): how far into its slice the watcher is when the stop is posed: the middle.
const INTO_THE_SLICE: Duration = Duration::from_millis(50);
/// Fixed (test): how far into its slice of 100 ms the watcher is when the stop is posed, in the
/// test of the cap of the slice: early, so that a slice not capped leaves 90 ms to wait.
const EARLY_IN_THE_SLICE: Duration = Duration::from_millis(10);
/// Fixed (test): the noise of scheduling, common to every bound of time here: a thread woken late
/// by a loaded machine, and the rest of a closing, may add it to a wait. Under the 50 ms (the rest
/// of the slice) that each fault adds at least.
const SLACK: Duration = Duration::from_millis(30);
/// Fixed (test): the slice of the watcher and the wait of the closing of the test of the turns,
/// their lowest values.
const SHORT_SLICE_US: u32 = 1_000;
/// See [`SHORT_SLICE_US`].
const SHORT_CLOSE_WAIT_MS: u32 = 1;
/// Fixed (test): how long a value never reached is awaited by slices of a millisecond.
const ARMED: Duration = Duration::from_millis(100);
/// Fixed (test): the most turns of the wait while [`ARMED`] passes: a hundred slices, and half
/// as many more for the machine, far under the thousands a slice of 0 ms gives.
const MOST_TURNS: u64 = 150;

/// The options of a device whose watcher waits by slices of `slice_us`, its closing waiting
/// `close_wait_ms`.
fn in_slices(slice_us: u32, close_wait_ms: u32) -> DeviceOptions {
    let mut options = DeviceOptions::default();
    options.watch.watch.metal_mode = MetalWatchMode::Slices;
    options.watch.watch.metal_slice_us = slice_us;
    options.watch.device.close_wait_ms = close_wait_ms;
    options
}

/// The watcher of `realization` awaits `armed` from another thread; the stop is posed `into` the
/// wait, and ends it: the instant of the stop.
fn stop_into_the_wait(realization: &MetalDevice, armed: &[NativeWait], into: Duration) -> Instant {
    let stopped = OnceLock::new();
    let (outcome, _) = posed_from_another_thread(realization, armed, &|| {
        std::thread::sleep(into);
        let _ = stopped.set(Instant::now());
        realization.cut_wait();
    });
    assert_eq!(outcome, WaitOutcome::Cut, "the stop ends the wait");
    *stopped.get().unwrap_or_else(|| panic!("the stop is posed"))
}

/// `a_stop_in_slices_ends_within_close_wait` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 221, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6 (e)), on
/// the card: a device opened by the layer, its watcher in slices of 100 ms, the closing waiting
/// 150 ms; a batch of its main queue held on the card by the brake of the boundary and submitted,
/// so that work stays in flight at the closing; the watcher awaits its value from another thread,
/// the stop is posed in the middle of a slice, then the device is let go by the layer. The device
/// closes within 150 ms counted from the stop (and a step of the closing, and the slack), the
/// batch held kept and counted (`kept_at_close` rose); then the brake is released. Faults seen
/// failing: the whole slice played past the deadline (the remainder taken off the wait of the
/// closing), the closing counting from its own start, `note_stop` taken off `cut_wait`: each
/// closes 50 ms late at least.
#[test]
#[ignore = "run by the step bridge-alloc of tools/check.sh: a bound of time, one test at a time, off load"]
fn a_stop_in_slices_ends_within_close_wait() {
    let options = in_slices(LONG_SLICE_US, CLOSE_WAIT_MS);
    let step = Duration::from_micros(u64::from(options.watch.device.metal_close_step_us));
    let Some(device) = open(&options) else {
        return;
    };
    let realization = metal(&device);
    let main = device.queues().native(QueueRole::Main);
    let bridge = realization.bridge();
    let queue = realization
        .native_queue(main)
        .unwrap_or_else(|error| panic!("the main queue: {error:?}"));
    let mut pool = bridge
        .create_pool(queue)
        .unwrap_or_else(|error| panic!("a pool: {error:?}"));
    let mut batch = bridge
        .open_batch(&mut pool, bridge::BatchKind::Image)
        .unwrap_or_else(|error| panic!("a batch: {error:?}"));
    let hold = batch
        .hold_until_released(bridge)
        .unwrap_or_else(|error| panic!("the batch held: {error:?}"));
    let mut batches = vec![batch];
    let mut spent = Vec::with_capacity(1);
    let value = bridge
        .submit(&mut batches, &[], &mut spent)
        .unwrap_or_else(|error| panic!("the batch held submitted: {error:?}"));
    // Its parts go back to their pool, and the pool, let go, keeps them in flight.
    drop((spent, pool));
    let stopped = stop_into_the_wait(
        realization,
        &[NativeWait { queue: main, value }],
        INTO_THE_SLICE,
    );
    let kept = bridge::kept_at_close();
    drop(device);
    let closed = stopped.elapsed();
    let kept = bridge::kept_at_close() - kept;
    hold.release();
    let most = Duration::from_millis(u64::from(CLOSE_WAIT_MS)) + step + SLACK;
    assert!(
        closed <= most,
        "closed {closed:?} after the stop, at most {most:?}"
    );
    assert!(kept > 0, "the batch held is kept and counted");
}

/// `a_slice_never_spins` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 221, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6 (i)): the watcher in slices
/// of 1 ms, the closing waiting 1 ms, their lowest values; a value never reached awaited from
/// another thread: in 100 ms, at most a hundred slices (and the slack), counted by the turns of the
/// wait of the realization; then a stop ends the wait within a slice. Fault seen failing: a slice
/// of 0 ms, thousands of waits of the event, the test falls.
#[test]
#[ignore = "run by the step bridge-alloc of tools/check.sh: a bound of time, one test at a time, off load"]
fn a_slice_never_spins() {
    let options = in_slices(SHORT_SLICE_US, SHORT_CLOSE_WAIT_MS);
    let Some(device) = open(&options) else {
        return;
    };
    let realization = metal(&device);
    let armed = never_reached(&device);
    let turns = || realization.watch.turns.load(Ordering::Relaxed);
    // The turns while the value is armed, and the time from the start of the pose to the stop.
    let read = OnceLock::new();
    let (outcome, took) = posed_from_another_thread(realization, &armed, &|| {
        let began = Instant::now();
        let before = turns();
        std::thread::sleep(ARMED);
        let waited = turns() - before;
        let _ = read.set((waited, began.elapsed()));
        realization.cut_wait();
    });
    let (waited, until_the_stop) = *read.get().unwrap_or_else(|| panic!("the pose ran"));
    assert!(
        waited <= MOST_TURNS,
        "{waited} turns of the wait in {ARMED:?}, at most {MOST_TURNS}"
    );
    // Within a slice and the noise of scheduling; the cap of the slice by the wait of the
    // closing is seen by `a_slice_never_outlasts_close_wait`.
    let within = Duration::from_micros(u64::from(SHORT_SLICE_US)) + SLACK;
    let stop = took.map(|took| took.saturating_sub(until_the_stop));
    assert!(
        outcome == WaitOutcome::Cut && stop.is_some_and(|stop| stop <= within),
        "the stop ends the wait within a slice: {outcome:?} after {stop:?}, at most {within:?}"
    );
}

/// `a_slice_never_outlasts_close_wait` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 221: no slice longer than
/// `gpu.device.close_wait_ms`): the watcher in slices of 100 ms asked, the closing waiting 1 ms;
/// a value never reached awaited from another thread, the stop posed 10 ms into the wait, then the
/// device let go by the layer: the wait ended and the device closed within 1 ms counted from the
/// stop, a step of the closing and the slack. Fault seen failing: the slice not capped by the wait
/// of the closing, the stop waits for the rest of a slice of 100 ms.
#[test]
#[ignore = "run by the step bridge-alloc of tools/check.sh: a bound of time, one test at a time, off load"]
fn a_slice_never_outlasts_close_wait() {
    let options = in_slices(LONG_SLICE_US, SHORT_CLOSE_WAIT_MS);
    let step = Duration::from_micros(u64::from(options.watch.device.metal_close_step_us));
    let Some(device) = open(&options) else {
        return;
    };
    let realization = metal(&device);
    let stopped = stop_into_the_wait(realization, &never_reached(&device), EARLY_IN_THE_SLICE);
    drop(device);
    let closed = stopped.elapsed();
    let most = Duration::from_millis(u64::from(SHORT_CLOSE_WAIT_MS)) + step + SLACK;
    assert!(
        closed <= most,
        "closed {closed:?} after the stop, at most {most:?}"
    );
}
