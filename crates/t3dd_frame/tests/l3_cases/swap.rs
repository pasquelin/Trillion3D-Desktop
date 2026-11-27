//! The swap of the game code between two steps (`docs/design/frame.md` §3.17 point 5): a
//! double of `CodeSwap`, without the host of the modules.

use core::time::Duration;
use std::sync::{Arc, Mutex};

use t3dd_base::Nanos;
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::service::{
    CodeSwap, FrameReloadSettings, ServiceContext, ServiceHook, ServiceHooks, ServiceTemplate,
};
use t3dd_frame::step::place_step_hooks;
use t3dd_frame::track::FrameError;

use super::service::commands;
use super::trial::{SECOND, add_served_track, core, ran};
use crate::l2_common::{Rig, STEP_120, locked, within};

/// A double of the reloader: says, at each swap, whether the world was out of a step and how
/// many steps it had opened, then sleeps past the cap of the pause.
struct Reloader {
    calls: Arc<Mutex<Vec<(bool, u64)>>>,
    sleep: Duration,
}

impl CodeSwap for Reloader {
    fn swap(&mut self, ctx: &mut ServiceContext<'_>) -> Result<(), FrameError> {
        locked(&self.calls).push((ctx.world.step().is_none(), ctx.world.steps_opened()));
        std::thread::sleep(self.sleep);
        Ok(())
    }
}

/// The swaps of the world of the main track, and those past the cap.
fn swaps(rig: &mut Rig) -> (u64, u64) {
    let Some(main) = rig.conductor.main_track() else {
        panic!("a main track");
    };
    let Some(lot) = rig.conductor.track_lot(main) else {
        panic!("the main track is home");
    };
    lot.world
        .resource::<ServiceHooks>()
        .map_or((0, 0), |hooks| (hooks.swaps, hooks.overran))
}

#[test]
fn code_swap_hook_runs_between_steps() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        assert!(place_step_hooks(&mut rig.conductor));
        // A cap of one step: a swap that sleeps two steps passes it.
        let reload = FrameReloadSettings { max_pause_steps: 1 };
        let service =
            match ServiceTemplate::main(Arc::new(commands()), rig.scheduler.clock(), &reload)
                .bound(&rig.scheduler)
            {
                Ok(graph) => graph,
                Err(error) => panic!("the graph of service: {error}"),
            };
        let (main, world) = add_served_track(&mut rig, "l3.swap", &[core(&SECOND)], false, service);
        let start = rig.conductor.time();
        rig.settle(start);
        // Without a hook, a lot of service calls nothing.
        rig.ask_service(main);
        rig.settle(start);
        assert_eq!(swaps(&mut rig), (0, 0));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let reloader = Reloader {
            calls: Arc::clone(&calls),
            sleep: Duration::from_nanos(2 * STEP_120),
        };
        assert!(
            rig.conductor
                .set_service_hook(Some(ServiceHook::CodeSwap(Box::new(reloader))))
        );
        rig.settle(Nanos(start.0 + STEP_120));
        rig.ask_service(main);
        rig.settle(Nanos(start.0 + STEP_120));
        rig.settle(Nanos(start.0 + 2 * STEP_120));
        // Called once, between two steps: the world out of a step, after its second step and
        // before its third; the pause past its cap, counted.
        assert_eq!(locked(&calls).clone(), vec![(true, 2)]);
        assert_eq!(swaps(&mut rig), (1, 1));
        assert_eq!(ran(world, "trial.second"), vec![0, 1, 2]);
        // Removed: called no more.
        assert!(rig.conductor.set_service_hook(None));
        rig.ask_service(main);
        rig.settle(Nanos(start.0 + 2 * STEP_120));
        assert_eq!(locked(&calls).len(), 1);
    });
}
