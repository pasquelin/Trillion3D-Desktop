//! The swap of the game code between two steps (`docs/design/frame.md` §3.17 point 5,
//! amendment 12 points 65 and 66): a double of `CodeSwap`, without the host of the modules; its
//! caps read in the copies of the main world at each swap; the hook kept in the state of the
//! service of the main track, even when it is placed while that state is out.

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NanoDuration, TrackId};
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::service::{CodeSwap, ServiceContext, ServiceHook, ServiceTemplate, SwapReport};
use t3dd_frame::settings::FrameReloadSettings;
use t3dd_frame::step::StepSystem;
use t3dd_frame::track::FrameError;
use t3dd_settings::SettingValue;

use super::commands::test_commands;
use super::trial::{SECOND, TestSettings, add_served_track, ran, service_graph};
use crate::l2_common::{Rig, STEP_120, wait_for, within, within_alone};
use t3dd_base::test_support::Lift;

/// A double of the reloader. Its look says `pending`, after it waits while `hold` is set: the
/// work of the lot before the swap, as long as the test wants. Its swap says, at each call,
/// whether the world was out of a step and how many steps it had opened; while `idle` is set,
/// finds nothing to swap; sleeps `sleep`, says its photo took `snapshot_ns`; while `fail` is
/// set, fails.
struct Reloader {
    calls: Arc<Mutex<Vec<(bool, u64)>>>,
    sleep: Duration,
    snapshot_ns: u64,
    pending: Arc<AtomicBool>,
    hold: Arc<AtomicBool>,
    entered: Arc<AtomicBool>,
    idle: Arc<AtomicBool>,
    fail: Arc<AtomicBool>,
}

impl Reloader {
    /// A double that writes in `calls`.
    fn new(calls: &Arc<Mutex<Vec<(bool, u64)>>>) -> Self {
        Self {
            calls: Arc::clone(calls),
            sleep: Duration::ZERO,
            snapshot_ns: 0,
            pending: Arc::new(AtomicBool::new(true)),
            hold: Arc::new(AtomicBool::new(false)),
            entered: Arc::new(AtomicBool::new(false)),
            idle: Arc::new(AtomicBool::new(false)),
            fail: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl CodeSwap for Reloader {
    fn has_pending(&self) -> bool {
        self.entered.store(true, Ordering::Release);
        // Held until the guard of the test (`Lift`) falls, whatever way the test ends. A hold
        // spans several waits of the test in a row (the look begun, the cap passed): at most the
        // bound of a whole test, as a last resort, never by itself before the test saw what it
        // must.
        t3dd_base::test_support::held_while(&self.hold);
        self.pending.load(Ordering::Acquire)
    }

    fn swap(&mut self, ctx: &mut ServiceContext<'_>) -> Result<Option<SwapReport>, FrameError> {
        self.calls.locked().push((
            ctx.world.step().is_none(),
            ctx.world
                .resource::<t3dd_frame::clock::SimClock>()
                .map_or(0, |clock| clock.tick.0 + 1),
        ));
        if self.idle.load(Ordering::Acquire) {
            return Ok(None);
        }
        std::thread::sleep(self.sleep);
        if self.fail.load(Ordering::Acquire) {
            return Err(t3dd_base::EngineError::new(
                t3dd_frame::track::codes::UNKNOWN_TRACK,
                t3dd_base::message!("the double of the reloader fails"),
            ));
        }
        Ok(Some(SwapReport {
            snapshot_ns: self.snapshot_ns,
        }))
    }
}

/// A rig whose main track has the graph of service of the main track, its world born in a
/// registry of `frame.reload.*`.
fn main_rig() -> (Rig, TrackId, t3dd_ecs::WorldId, TestSettings) {
    let mut rig = Rig::new(2, &FrameSettings::default());
    // The registry on the clock of the scheduler, as the facade builds it.
    let main_service = ServiceTemplate::main(Arc::new(test_commands(Some(rig.scheduler.clock()))));
    let service = service_graph(&rig, main_service);
    let (main, world) = add_served_track(
        &mut rig,
        "l3.swap",
        &[StepSystem::core(&SECOND)],
        false,
        service,
    );
    let mut settings = TestSettings::new(&[("frame", FrameReloadSettings::DECL)]);
    settings.born(&mut rig, main, "main");
    (rig, main, world, settings)
}

/// The swaps of the main service, and those past a cap.
fn swaps(rig: &mut Rig) -> (u64, u64) {
    rig.conductor.main_service_load().map_or((0, 0), |load| {
        (load.counts.swaps, load.counts.swaps_overran)
    })
}

/// Asserts that a lot of service asked of `main` swaps within its caps, that `value` is then
/// written to the cap `name`, applied to the world at its next boundary, and that the next lot
/// of service swaps past it.
#[track_caller]
fn swapped_around_a_write(
    rig: &mut Rig,
    settings: &mut TestSettings,
    main: TrackId,
    name: &str,
    value: u64,
) {
    let start = rig.conductor.time();
    rig.settle(start);
    rig.ask_service(main);
    rig.settle(start);
    assert_eq!(swaps(rig), (1, 0), "before {name} = {value}");
    settings.write(rig, main, name, SettingValue::Unsigned(value));
    rig.settle(start.saturating_add(NanoDuration(STEP_120)));
    rig.ask_service(main);
    rig.settle(start.saturating_add(NanoDuration(STEP_120)));
    assert_eq!(swaps(rig), (2, 1), "after {name} = {value}");
}

#[test]
fn code_swap_hook_runs_between_steps() {
    within(|| {
        let (mut rig, main, world, _settings) = main_rig();
        let start = rig.conductor.time();
        rig.settle(start);
        // Without a hook, a lot of service calls nothing.
        rig.ask_service(main);
        rig.settle(start);
        assert_eq!(swaps(&mut rig), (0, 0));
        let calls = Arc::new(Mutex::new(Vec::new()));
        rig.conductor
            .set_service_hook(Some(ServiceHook::CodeSwap(Box::new(Reloader::new(&calls)))));
        rig.settle(start.saturating_add(NanoDuration(STEP_120)));
        rig.ask_service(main);
        rig.settle(start.saturating_add(NanoDuration(STEP_120)));
        rig.settle(start.saturating_add(NanoDuration(2 * STEP_120)));
        // Called once, between two steps: the world out of a step, after its second step and
        // before its third; within its caps.
        assert_eq!(calls.locked().clone(), vec![(true, 2)]);
        assert_eq!(swaps(&mut rig), (1, 0));
        assert_eq!(ran(world, "trial.second"), vec![0, 1, 2]);
        // Removed: called no more.
        rig.conductor.set_service_hook(None);
        rig.ask_service(main);
        rig.settle(start.saturating_add(NanoDuration(2 * STEP_120)));
        assert_eq!(calls.locked().len(), 1);
    });
}

#[test]
fn reload_caps_read_at_each_swap() {
    within(|| {
        let (mut rig, main, _, mut settings) = main_rig();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut reloader = Reloader::new(&calls);
        reloader.sleep = Duration::from_nanos(2 * STEP_120);
        rig.conductor
            .set_service_hook(Some(ServiceHook::CodeSwap(Box::new(reloader))));
        // A cap far past any pause the machine may give the double, whatever its load.
        settings.write(
            &mut rig,
            main,
            FrameReloadSettings::MAX_PAUSE_STEPS_NAME,
            SettingValue::Unsigned(10_000),
        );
        // A pause of about two steps under the cap; then the cap set to one step, read at the
        // swap.
        swapped_around_a_write(
            &mut rig,
            &mut settings,
            main,
            FrameReloadSettings::MAX_PAUSE_STEPS_NAME,
            1,
        );
    });
}

#[test]
fn snapshot_over_its_cap_is_told() {
    within(|| {
        let (mut rig, main, _, mut settings) = main_rig();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut reloader = Reloader::new(&calls);
        // A photo of half a step: under the cap of a whole step declared.
        reloader.snapshot_ns = STEP_120 / 2;
        rig.conductor
            .set_service_hook(Some(ServiceHook::CodeSwap(Box::new(reloader))));
        // Then the cap set to a tenth of a step: the same photo passes it, and is told.
        swapped_around_a_write(
            &mut rig,
            &mut settings,
            main,
            FrameReloadSettings::SNAPSHOT_MAX_PERMILLE_NAME,
            100,
        );
    });
}

#[test]
fn service_hook_placed_while_out_waits_for_the_return() {
    within(|| {
        let (mut rig, main, _, _settings) = main_rig();
        let first = Arc::new(Mutex::new(Vec::new()));
        let held = Reloader::new(&first);
        let hold = Arc::clone(&held.hold);
        let entered = Arc::clone(&held.entered);
        // Lifted even if an assertion below fails: the worker never spins forever.
        let lift = Lift::holding(&hold);
        rig.conductor
            .set_service_hook(Some(ServiceHook::CodeSwap(Box::new(held))));
        let start = rig.conductor.time();
        rig.settle(start);
        rig.ask_service(main);
        rig.cycle(start);
        wait_for("the look of the hook began", || {
            entered.load(Ordering::Acquire)
        });
        // The state of the service is out, in the lot: the hook placed now is kept.
        assert!(rig.conductor.main_service_load().is_none());
        let second = Arc::new(Mutex::new(Vec::new()));
        rig.conductor
            .set_service_hook(Some(ServiceHook::CodeSwap(Box::new(Reloader::new(
                &second,
            )))));
        drop(lift);
        rig.settle(start);
        // Placed at the return: the next lot of service calls the second hook, not the first.
        rig.ask_service(main);
        rig.settle(start);
        assert_eq!(first.locked().len(), 1);
        assert_eq!(second.locked().len(), 1);
    });
}

#[test]
fn swap_counted_only_when_code_swapped() {
    within(|| {
        let (mut rig, main, _, _settings) = main_rig();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let reloader = Reloader::new(&calls);
        let pending = Arc::clone(&reloader.pending);
        let idle = Arc::clone(&reloader.idle);
        let fail = Arc::clone(&reloader.fail);
        pending.store(false, Ordering::Release);
        rig.conductor
            .set_service_hook(Some(ServiceHook::CodeSwap(Box::new(reloader))));
        let start = rig.conductor.time();
        rig.settle(start);
        // Nothing waits: the swap is not called, nothing counted.
        rig.ask_service(main);
        rig.settle(start);
        assert!(calls.locked().is_empty());
        assert_eq!(counts(&mut rig), (0, 0, 0));
        // Called, what waited went away: nothing counted.
        pending.store(true, Ordering::Release);
        idle.store(true, Ordering::Release);
        rig.ask_service(main);
        rig.settle(start);
        assert_eq!(calls.locked().len(), 1);
        assert_eq!(counts(&mut rig), (0, 0, 0));
        // A swap that fails: counted as failed, not as a swap.
        idle.store(false, Ordering::Release);
        fail.store(true, Ordering::Release);
        rig.ask_service(main);
        rig.settle(start);
        assert_eq!(counts(&mut rig), (0, 1, 0));
        // A swap made: counted.
        fail.store(false, Ordering::Release);
        rig.ask_service(main);
        rig.settle(start);
        assert_eq!(calls.locked().len(), 3);
        assert_eq!(counts(&mut rig), (1, 1, 0));
    });
}

/// The swaps made, failed and past a cap.
fn counts(rig: &mut Rig) -> (u64, u64, u64) {
    rig.conductor.main_service_load().map_or((0, 0, 0), |load| {
        (
            load.counts.swaps,
            load.counts.swaps_failed,
            load.counts.swaps_overran,
        )
    })
}

#[test]
fn failed_swap_compared_with_its_caps() {
    within(|| {
        let (mut rig, main, _, mut settings) = main_rig();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut reloader = Reloader::new(&calls);
        // A swap that holds the steps two nominal steps, then fails.
        reloader.sleep = Duration::from_nanos(2 * STEP_120);
        reloader.fail.store(true, Ordering::Release);
        rig.conductor
            .set_service_hook(Some(ServiceHook::CodeSwap(Box::new(reloader))));
        settings.write(
            &mut rig,
            main,
            FrameReloadSettings::MAX_PAUSE_STEPS_NAME,
            SettingValue::Unsigned(1),
        );
        let start = rig.conductor.time();
        rig.settle(start);
        rig.ask_service(main);
        rig.settle(start);
        // Failed, and past its cap of one step: both are said.
        assert_eq!(counts(&mut rig), (0, 1, 1));
    });
}

/// The cap of the pause of the test below, in nominal steps: the work of the lot before the
/// swap lasts past it, and the swap after it, a few microseconds without a sleep, stays under
/// it by twice the margin of the tests under the default cap.
const HELD_STEPS: u64 = 60;

#[test]
fn swap_pause_leaves_out_the_work_of_the_lot_before_it() {
    // Alone among the tests of the program: their load never holds the worker between the two
    // reads of the clock around the swap.
    within_alone(|| {
        let (mut rig, main, _, mut settings) = main_rig();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let reloader = Reloader::new(&calls);
        let hold = Arc::clone(&reloader.hold);
        let entered = Arc::clone(&reloader.entered);
        rig.conductor
            .set_service_hook(Some(ServiceHook::CodeSwap(Box::new(reloader))));
        settings.write(
            &mut rig,
            main,
            FrameReloadSettings::MAX_PAUSE_STEPS_NAME,
            SettingValue::Unsigned(HELD_STEPS),
        );
        let start = rig.conductor.time();
        rig.settle(start);
        // The lot of service works, before the swap, past the cap of the pause: the look of the
        // double is held until the clock of the engine has passed it.
        let lift = Lift::holding(&hold);
        rig.ask_service(main);
        rig.cycle(start);
        wait_for("the look of the hook began", || {
            entered.load(Ordering::Acquire)
        });
        let clock = rig.scheduler.clock();
        let held_from = clock.now().0;
        let cap = HELD_STEPS * STEP_120;
        wait_for("the work before the swap passed the cap", || {
            clock.now().0.saturating_sub(held_from) > cap
        });
        drop(lift);
        rig.settle(start);
        // A swap made, short: under its cap, nothing said overran.
        assert_eq!(calls.locked().len(), 1);
        assert_eq!(counts(&mut rig), (1, 0, 0));
    });
}
