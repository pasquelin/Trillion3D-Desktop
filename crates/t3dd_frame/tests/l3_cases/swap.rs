//! The swap of the game code between two steps (`docs/design/frame.md` §3.17 point 5,
//! amendment 12 points 65 and 66): a double of `CodeSwap`, without the host of the modules; its
//! caps read in the copies of the main world at each swap; the hook kept in the state of the
//! service of the main track, even when it is placed while that state is out.

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex};

use t3dd_base::{Nanos, TrackId};
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::service::{CodeSwap, ServiceContext, ServiceHook, ServiceTemplate, SwapReport};
use t3dd_frame::settings::FrameReloadSettings;
use t3dd_frame::track::FrameError;
use t3dd_settings::SettingValue;

use super::commands::test_commands;
use super::trial::{SECOND, TestSettings, add_served_track, core, ran, service_graph};
use crate::l2_common::{Lift, Rig, STEP_120, locked, wait_for, within};

/// A double of the reloader: says, at each call, whether the world was out of a step and how
/// many steps it had opened; sleeps `sleep`, says its photo took `snapshot_ns`; while `hold`
/// is set, waits before it ends; while `idle` is set, has nothing to swap; while `fail` is
/// set, fails.
struct Reloader {
    calls: Arc<Mutex<Vec<(bool, u64)>>>,
    sleep: Duration,
    snapshot_ns: u64,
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
            hold: Arc::new(AtomicBool::new(false)),
            entered: Arc::new(AtomicBool::new(false)),
            idle: Arc::new(AtomicBool::new(false)),
            fail: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl CodeSwap for Reloader {
    fn swap(&mut self, ctx: &mut ServiceContext<'_>) -> Result<Option<SwapReport>, FrameError> {
        self.entered.store(true, Ordering::Release);
        locked(&self.calls).push((ctx.world.step().is_none(), ctx.world.steps_opened()));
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
        while self.hold.load(Ordering::Acquire) {
            std::thread::yield_now();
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
    let main_service = ServiceTemplate::main(Arc::new(test_commands()), rig.scheduler.clock());
    let service = service_graph(&rig, main_service);
    let (main, world) = add_served_track(&mut rig, "l3.swap", &[core(&SECOND)], false, service);
    let mut settings = TestSettings::new(&[("frame", FrameReloadSettings::DECL)]);
    settings.born(&mut rig, main, "main");
    (rig, main, world, settings)
}

/// The swaps of the main service, and those past a cap.
fn swaps(rig: &mut Rig) -> (u64, u64) {
    rig.conductor
        .main_service_load()
        .map_or((0, 0), |load| (load.swaps, load.swaps_overran))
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
        rig.settle(Nanos(start.0 + STEP_120));
        rig.ask_service(main);
        rig.settle(Nanos(start.0 + STEP_120));
        rig.settle(Nanos(start.0 + 2 * STEP_120));
        // Called once, between two steps: the world out of a step, after its second step and
        // before its third; within its caps.
        assert_eq!(locked(&calls).clone(), vec![(true, 2)]);
        assert_eq!(swaps(&mut rig), (1, 0));
        assert_eq!(ran(world, "trial.second"), vec![0, 1, 2]);
        // Removed: called no more.
        rig.conductor.set_service_hook(None);
        rig.ask_service(main);
        rig.settle(Nanos(start.0 + 2 * STEP_120));
        assert_eq!(locked(&calls).len(), 1);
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
            "frame.reload.max_pause_steps",
            SettingValue::Unsigned(10_000),
        );
        let start = rig.conductor.time();
        rig.settle(start);
        // A pause of about two steps under the cap.
        rig.ask_service(main);
        rig.settle(start);
        assert_eq!(swaps(&mut rig), (1, 0));
        // The cap set to one step, applied to the world at its next boundary, read at the swap.
        settings.write(
            &mut rig,
            main,
            "frame.reload.max_pause_steps",
            SettingValue::Unsigned(1),
        );
        rig.settle(Nanos(start.0 + STEP_120));
        rig.ask_service(main);
        rig.settle(Nanos(start.0 + STEP_120));
        assert_eq!(swaps(&mut rig), (2, 1));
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
        let start = rig.conductor.time();
        rig.settle(start);
        rig.ask_service(main);
        rig.settle(start);
        assert_eq!(swaps(&mut rig), (1, 0));
        // The cap set to a tenth of a step: the same photo passes it, and is told.
        settings.write(
            &mut rig,
            main,
            "frame.reload.snapshot_max_permille",
            SettingValue::Unsigned(100),
        );
        rig.settle(Nanos(start.0 + STEP_120));
        rig.ask_service(main);
        rig.settle(Nanos(start.0 + STEP_120));
        assert_eq!(swaps(&mut rig), (2, 1));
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
        wait_for("the swap began", || entered.load(Ordering::Acquire));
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
        assert_eq!(locked(&first).len(), 1);
        assert_eq!(locked(&second).len(), 1);
    });
}

#[test]
fn swap_counted_only_when_code_swapped() {
    within(|| {
        let (mut rig, main, _, _settings) = main_rig();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let reloader = Reloader::new(&calls);
        let idle = Arc::clone(&reloader.idle);
        let fail = Arc::clone(&reloader.fail);
        idle.store(true, Ordering::Release);
        rig.conductor
            .set_service_hook(Some(ServiceHook::CodeSwap(Box::new(reloader))));
        let start = rig.conductor.time();
        rig.settle(start);
        // Called, nothing to swap: nothing counted.
        rig.ask_service(main);
        rig.settle(start);
        assert_eq!(locked(&calls).len(), 1);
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
        assert_eq!(locked(&calls).len(), 3);
        assert_eq!(counts(&mut rig), (1, 1, 0));
    });
}

/// The swaps made, failed and past a cap.
fn counts(rig: &mut Rig) -> (u64, u64, u64) {
    rig.conductor.main_service_load().map_or((0, 0, 0), |load| {
        (load.swaps, load.swaps_failed, load.swaps_overran)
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
            "frame.reload.max_pause_steps",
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
