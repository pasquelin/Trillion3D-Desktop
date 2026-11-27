//! The swap of the game code between two steps (`docs/design/frame.md` §3.17 point 5): a hook
//! of the service lot of the main track, `ServiceHook::CodeSwap`, called when no system runs,
//! its whole pause capped by `frame.reload.max_pause_steps` nominal steps; past the cap, the
//! steps start again late and the journal says so (`frame.reload_overran`). The reloader is
//! P7's; without it the hook is empty, one test of an empty `Option` per lot of service.
//!
//! The hook is kept in the main track's world, in the resource `ServiceHooks` (declared with
//! the resources of the step): the service lot reaches it through its input, without a lock.

use std::sync::Mutex;

use t3dd_base::{MonotonicClock, TrackId};
use t3dd_ecs::World;
use t3dd_reflect::Reflect;
use t3dd_settings::Settings;
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use crate::conductor::FrameConductor;
use crate::step::lot_of;
use crate::track::FrameError;

/// What a hook of the service lot is lent: the track served and its world, between two of its
/// steps.
pub struct ServiceContext<'a> {
    /// The track served.
    pub track: TrackId,
    /// Its world, out of a step.
    pub world: &'a mut World,
}

/// The swap of the game code (P7's reloader), between two steps.
pub trait CodeSwap: Send {
    /// Swaps the code: the photo of reload, the code replaced, the modules touched stopped and
    /// installed again, their fields read back.
    ///
    /// # Errors
    ///
    /// Why the swap failed: the steps go on with the code before.
    fn swap(&mut self, ctx: &mut ServiceContext<'_>) -> Result<(), FrameError>;
}

/// A hook of the service lot.
pub enum ServiceHook {
    /// The swap of the game code.
    CodeSwap(Box<dyn CodeSwap>),
}

/// The settings `frame.reload.*`, read when the graph of service is compiled.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.reload_settings", version = 1, default)]
#[settings(domain = "frame.reload", group = none)]
pub struct FrameReloadSettings {
    /// The cap of the whole pause of a swap of the game code, its photo included, in nominal
    /// steps of the track.
    #[reflect(range(1..=10_000), unit = "count(ticks)")]
    #[setting(default = 30, machine = none,
              origin = "reasoning: 30 steps are 250 ms at 120 steps a second, under what an author takes for a hang; in steps, it follows the rate",
              sources = "session", writer = author,
              takes_effect = reload(host, reason = "the graph of service is compiled with it"))]
    pub max_pause_steps: u32,
}

/// The hooks of the service lot of the main track and what they did, a resource of its world.
/// The mutex is never locked: the node of the hook reaches it in `&mut`, through
/// `Mutex::get_mut`, which only makes the hook, `Send` and not `Sync`, fit in a resource.
#[derive(Default)]
pub struct ServiceHooks {
    hook: Mutex<Option<ServiceHook>>,
    /// Whether a hook is placed: read without a write, so that a lot of service without a hook
    /// pays one read.
    placed: bool,
    /// The swaps run.
    pub swaps: u64,
    /// The swaps whose pause passed the cap.
    pub overran: u64,
}

impl FrameConductor {
    /// Places the hook of the service lot; none removes it. Kept in the world of the main
    /// track, which must be home and declare the resources of the step: `false` otherwise,
    /// nothing placed.
    pub fn set_service_hook(&mut self, hook: Option<ServiceHook>) -> bool {
        let Some(main) = self.main_track() else {
            return false;
        };
        let Some(lot) = self.track_lot(main) else {
            return false;
        };
        let placed = hook.is_some();
        let held = match lot.world.resource_mut::<ServiceHooks>() {
            Ok(mut hooks) => {
                let Ok(slot) = hooks.hook.get_mut() else {
                    return false;
                };
                *slot = hook;
                hooks.placed = placed;
                return true;
            }
            Err(_) => ServiceHooks {
                hook: Mutex::new(hook),
                placed,
                swaps: 0,
                overran: 0,
            },
        };
        lot.world.insert_resource(held).is_ok()
    }
}

/// The node of the hooks of the service lot of the main track.
pub(crate) struct ServiceHookNode {
    pub(crate) clock: MonotonicClock,
    pub(crate) max_pause_steps: u32,
}

impl ExclusiveTask for ServiceHookNode {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let lot = lot_of(input)?;
        let track = lot.track();
        let step_ns = lot.plan.step.duration_ns;
        // Without a hook: one read.
        if !lot
            .world
            .resource::<ServiceHooks>()
            .is_ok_and(|hooks| hooks.placed)
        {
            return Ok(ExclusiveOutcome::Continue);
        }
        // Taken out of the world while it swaps on it: moved, nothing allocated.
        let taken = match lot.world.resource_mut::<ServiceHooks>() {
            Ok(mut hooks) => hooks.hook.get_mut().ok().and_then(Option::take),
            Err(_) => None,
        };
        let Some(mut hook) = taken else {
            return Ok(ExclusiveOutcome::Continue);
        };
        let started = self.clock.now();
        let result = match &mut hook {
            ServiceHook::CodeSwap(swap) => swap.swap(&mut ServiceContext {
                track,
                world: &mut lot.world,
            }),
        };
        let pause = self.clock.now().0.saturating_sub(started.0);
        let cap = step_ns.saturating_mul(u64::from(self.max_pause_steps));
        if let Ok(mut hooks) = lot.world.resource_mut::<ServiceHooks>() {
            hooks.swaps = hooks.swaps.saturating_add(1);
            if pause > cap {
                hooks.overran = hooks.overran.saturating_add(1);
                t3dd_journal::journal!(
                    warn,
                    "frame",
                    "frame.reload_overran: the swap of the code paused the track {} ns, past its cap of {} ns",
                    pause,
                    cap
                );
            }
            if let Ok(slot) = hooks.hook.get_mut() {
                *slot = Some(hook);
            }
        }
        if let Err(error) = result {
            t3dd_journal::journal!(
                warn,
                "frame",
                "the swap of the code failed ({}): the steps go on with the code before",
                error.code.as_str()
            );
        }
        Ok(ExclusiveOutcome::Continue)
    }
}
