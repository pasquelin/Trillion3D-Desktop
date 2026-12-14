//! The swap of the game code between two steps (`docs/design/frame.md` §3.17): a hook of the
//! service lot of the main track, `ServiceHook::CodeSwap`, called when no system runs. Its whole
//! pause is capped by `frame.reload.max_pause_steps` nominal steps and its photo of reload by
//! `frame.reload.snapshot_max_permille` of a nominal step, both read in the copies of the main
//! world at the swap; past a cap, the steps start again late, the swap is counted and the
//! journal says which part overran (`frame.reload_overran`). The pause is that of the swap
//! alone, from just before it to its return. The reloader is P7's; without it the hook is empty,
//! one test of an empty `Option` per lot of service; with it and nothing waiting, one look, the
//! clock not read.
//!
//! The hook is kept in the state of the service of the main track (`MainServiceLoad::hook`),
//! which the lot of service reaches in `&mut` through its input.

use t3dd_base::{MonotonicClock, PERMILLE, TrackId};
use t3dd_ecs::World;
use t3dd_settings::SettingRef;
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use crate::conductor::OutputBoard;
use crate::settings::{FrameReloadSettings, read_copy};
use crate::step::lot_of;
use crate::track::FrameError;

/// Fixed (format): the name the journal lines of a swap past one of its caps start with.
const RELOAD_OVERRAN_LINE: &str = "frame.reload_overran";

/// What a hook of the service lot is lent: the track served and its world, between two of its
/// steps, and the board of the outputs.
pub struct ServiceContext<'a> {
    /// The track served.
    pub track: TrackId,
    /// Its world, out of a step.
    pub world: &'a mut World,
    /// The board of the outputs (`frame.md` amendment 24 point 4): a module installed keeps a
    /// clone of it, off the frame, and takes from it its handle of image requests and, for each
    /// stage it knows, its activity. `None` in a host without a conductor (a loop without a
    /// track, a test without an image): the module asks no image.
    pub output: Option<&'a OutputBoard>,
}

/// What a swap of the code says of itself: the duration of its photo of reload.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct SwapReport {
    /// The duration of the photo of reload, in nanoseconds.
    pub snapshot_ns: u64,
}

/// The swap of the game code (P7's reloader), between two steps.
pub trait CodeSwap: Send {
    /// Whether code waits to be swapped: a look without cost (one read), at each lot of
    /// service. `false`: neither `swap` nor the clock is called.
    fn has_pending(&self) -> bool;

    /// Swaps the code, called when `has_pending` said some waits: the photo of reload, the
    /// code replaced, the modules touched stopped and installed again, their fields read back.
    /// `None`: what waited went away, nothing counted.
    ///
    /// # Errors
    ///
    /// Why the swap failed: the steps go on with the code before.
    fn swap(&mut self, ctx: &mut ServiceContext<'_>) -> Result<Option<SwapReport>, FrameError>;
}

/// A hook of the service lot.
pub enum ServiceHook {
    /// The swap of the game code.
    CodeSwap(Box<dyn CodeSwap>),
}

/// The node of the hook of the service lot of the main track.
pub(crate) struct ServiceHookNode {
    pub(crate) clock: MonotonicClock,
}

/// The caps of a swap in the copies of `world`: the declared defaults where it has none.
fn caps(world: &World) -> (u64, u64) {
    let declared = FrameReloadSettings::default();
    let read = read_copy(world, FrameReloadSettings::DECL, |copy| {
        let unsigned = |setting: SettingRef| copy.read(setting.field).as_unsigned();
        Some((
            unsigned(FrameReloadSettings::MAX_PAUSE_STEPS),
            unsigned(FrameReloadSettings::SNAPSHOT_MAX_PERMILLE),
        ))
    });
    let (pause, snapshot) = read.unwrap_or((None, None));
    (
        pause.unwrap_or(u64::from(declared.max_pause_steps)),
        snapshot.unwrap_or(u64::from(declared.snapshot_max_permille)),
    )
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
        let world = &mut lot.world;
        let Some(load) = lot.service.main.as_deref_mut() else {
            return Ok(ExclusiveOutcome::Continue);
        };
        let Some(hook) = load.hook.as_mut() else {
            return Ok(ExclusiveOutcome::Continue);
        };
        let ServiceHook::CodeSwap(swap) = hook;
        // Nothing waits: neither the swap nor the clock is called.
        if !swap.has_pending() {
            return Ok(ExclusiveOutcome::Continue);
        }
        // The pause of the swap alone, from just before it to its return: never the work of
        // the lot before it (the settings applied, the publications).
        let started = self.clock.now();
        let result = swap.swap(&mut ServiceContext {
            track,
            world,
            output: load.output.as_ref(),
        });
        let snapshot = match &result {
            // What waited went away: nothing counted, no cap read.
            Ok(None) => return Ok(ExclusiveOutcome::Continue),
            Ok(Some(report)) => report.snapshot_ns,
            // A failed swap has no photo: compared with the cap of the pause only.
            Err(_) => 0,
        };
        let pause = self.clock.now().0.saturating_sub(started.0);
        match &result {
            Ok(_) => load.counts.swaps = load.counts.swaps.saturating_add(1),
            Err(error) => {
                load.counts.swaps_failed = load.counts.swaps_failed.saturating_add(1);
                t3dd_journal::journal!(
                    warn,
                    "frame",
                    "the swap of the code failed ({}): the steps go on with the code before",
                    error.code.as_str()
                );
            }
        }
        // The caps are read after a swap tried only, in the copies of the main world.
        let (pause_steps, snapshot_permille) = caps(world);
        let pause_cap = step_ns.saturating_mul(pause_steps);
        let snapshot_cap = u64::try_from(
            u128::from(step_ns) * u128::from(snapshot_permille) / u128::from(PERMILLE),
        )
        .unwrap_or(u64::MAX);
        let pause_over = pause > pause_cap;
        let snapshot_over = snapshot > snapshot_cap;
        if pause_over || snapshot_over {
            load.counts.swaps_overran = load.counts.swaps_overran.saturating_add(1);
        }
        if pause_over {
            t3dd_journal::journal!(
                warn,
                "frame",
                t3dd_journal::joined_text!(
                    RELOAD_OVERRAN_LINE,
                    t3dd_journal::CODE_SEPARATOR,
                    "the pause of the swap of the code lasted {} ns, past its cap of {} ns"
                ),
                pause,
                pause_cap
            );
        }
        if snapshot_over {
            t3dd_journal::journal!(
                warn,
                "frame",
                t3dd_journal::joined_text!(
                    RELOAD_OVERRAN_LINE,
                    t3dd_journal::CODE_SEPARATOR,
                    "the photo of reload of the swap lasted {} ns, past its cap of {} ns"
                ),
                snapshot,
                snapshot_cap
            );
        }
        Ok(ExclusiveOutcome::Continue)
    }
}
