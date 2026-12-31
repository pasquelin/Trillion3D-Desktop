//! Node 10 of the step, the closing node (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` §3.7), and the hook of end
//! of the lots of steps. Node 10, exclusive and final: closes the step in the slot of the lot,
//! then in the world (its write summary over the systems of the graph, `World::written_in`),
//! gives what the summary says to the sleep of the track (`crate::idle`), counts the step down
//! in the plan of the lot, then re-arms the graph for the next step of the lot or gives the
//! input back to the port. The hook: a run that failed or ended leaves the
//! step its world is still in (`World::abandon_step`), on the worker that ends the run, before
//! the lot is deposited: the world always comes back to the conductor out of a step.

use std::sync::Arc;

use t3dd_base::{HasErrorCode, TickIndex};
use t3dd_ecs::change::NodeSet;
use t3dd_ecs::change::WorldVersion;
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, RunOutcome, TaskContext, TaskFault};

use super::boundary::fault;
use super::codes;
use super::on_world::lot_of;
use crate::conductor::{FrameConductor, LotKind, TrackLot};
use crate::idle::SleepRule;
use crate::publish::PublishFeed;

/// Node 10 of the graph of a step, which closes it: the nodes of the systems whose writes the
/// write summary reads, and what decides the sleep of the track from it.
pub(crate) struct ClosingNode {
    pub(crate) executed: NodeSet,
    pub(crate) sleep: SleepRule,
    /// What the publication of the step wrote, for a world that publishes.
    pub(crate) publication: Option<Arc<PublishFeed>>,
}

impl ExclusiveTask for ClosingNode {
    fn run(
        &self,
        ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        if PANIC_ONCE.swap(false, core::sync::atomic::Ordering::SeqCst) {
            panic!("the closing node of a step panics, as a test asked");
        }
        let lot = lot_of(input)?;
        // The step of the track closes first, under the clock node 1 opened it with and handed
        // in the lot, never read again in the world. The room of the index of the slot is
        // checked before anything is handed over: a refusal hands nothing over, leaves the
        // cursor of the publication where it was, and the world in the step, which the hook of
        // end leaves.
        let clock = match &lot.slot {
            Some(slot) if slot.is_full() => {
                return Err(TaskFault {
                    code: codes::SEGMENT_INDEX_FULL,
                });
            }
            Some(_) => Some(lot.step_clock),
            None => None,
        };
        // What node 9 wrote, exchanged against the lanes of the slot, in the order of its parts.
        hold_publication(lot, self.publication.as_ref());
        if let Some(publication) = &self.publication {
            let sheared = publication
                .hand_over(lot.slot.as_mut(), lot.world.step(), &mut lot.reserves)
                .map_err(|error| TaskFault { code: error.code() })?;
            // Written only when a part counted: nothing more on a step without a sheared row.
            if sheared != 0 {
                lot.sheared_rows = lot.sheared_rows.saturating_add(sheared);
            }
        }
        // The end of the step's segment in the lanes the publication filled: the room was
        // checked above.
        if let (Some(slot), Some(clock)) = (lot.slot.as_mut(), clock) {
            slot.close_tick(clock).map_err(|_| TaskFault {
                code: codes::SEGMENT_INDEX_FULL,
            })?;
        }
        if let Some(step) = lot.world.step() {
            lot.world
                .enter_node(WorldVersion(ctx.version()))
                .map_err(fault)?;
            // Under `frame.idle.verify`, in a step the sleep would have skipped: the systems
            // that write there, and what wrote without naming one, read before the summary
            // closes the step.
            if self.sleep.watching() {
                lot.world.writers_in(step, &self.executed, &mut lot.writers);
                lot.unnamed = lot.world.unnamed_writes_in(step);
            }
            // The summary closes the step; whether it wrote is what the sleep of the track is
            // decided on, at the last step of the lot, with the deadlines its systems asked for.
            let wrote = lot.world.written_in(step, &self.executed);
            // The record of the step in the history of the track.
            if let Some(history) = lot.history.as_mut() {
                let duration = lot.plan.variable_ns.unwrap_or(lot.plan.step.duration_ns);
                history.close_step(lot.plan.first, wrote, false, duration);
                // The fingerprint of the world at the end of the step, at the steps
                // `frame.fingerprint.every_ticks` falls on.
                history.note_print(lot.plan.first, &lot.world);
            }
            let graph = self.executed.graph();
            let last = lot.plan.ticks <= 1;
            self.sleep.follow_suspensions(ctx, lot, graph);
            if let Some(sleep) = self.sleep.after_step(lot, wrote, last, graph) {
                lot.sleep = sleep;
            }
            // At the end of the last step: at a variable step, what its deadlines need of the
            // master's images, sleep on or off.
            if last {
                lot.images_wanted = self.sleep.images_wanted(lot, graph);
            }
            // The resume a lot carried is seen at its first step closed.
            lot.resumed = false;
        }
        Ok(count_down(lot))
    }
}

/// Makes `publication` the one the lot of the track holds, for the trim of its lot of service
/// (`TrackLot::publication`): one comparison of two words when it already is; a graph of steps
/// that takes the place of another sets it once, an atomic count of a shared pointer, nothing
/// allocated; a graph without a publication (the types of the placements gone with a module)
/// lets the one before go, so that no trim walks the cases of a publication gone.
#[inline]
fn hold_publication(lot: &mut TrackLot, publication: Option<&Arc<PublishFeed>>) {
    let held = match (&lot.publication, publication) {
        (Some(held), Some(publication)) => Arc::ptr_eq(held, publication),
        (None, None) => true,
        _ => false,
    };
    if !held {
        lot.publication = publication.map(Arc::clone);
    }
}

/// The step closes: the plan of the lot starts at the next step, one step fewer; the graph
/// re-arms while steps are left.
#[inline]
fn count_down(lot: &mut TrackLot) -> ExclusiveOutcome {
    let plan = &mut lot.plan;
    plan.first = TickIndex(plan.first.0.saturating_add(1));
    plan.ticks = plan.ticks.saturating_sub(1);
    if plan.ticks > 0 {
        ExclusiveOutcome::RepeatStep
    } else {
        ExclusiveOutcome::Finish
    }
}

/// The hook of end of the runs of steps, called for every outcome but `Done`: a run that failed
/// or ended leaves the step its world is in (`003-graphe-d-un-pas.md` A13.81 (b)). A run ended inside an
/// open step is a fault of a variant: said here; the conductor pauses the track as after a
/// failure. A pause never opened a step, and a run done closed its own.
fn step_run_end(input: &mut dyn RunInput, outcome: &RunOutcome) {
    let Some(lot) = input.as_any_mut().downcast_mut::<TrackLot>() else {
        return;
    };
    if lot.world.step().is_none() {
        return;
    }
    if matches!(outcome, RunOutcome::Ended { .. }) {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "a lot of steps ended inside the open step {}: the step is left, and the track pauses",
            lot.plan.first.0
        );
    }
    lot.world.abandon_step();
}

/// Places the hooks of the lots of steps on `conductor`, which does it when it is made: once;
/// `false` when a hook was already placed.
pub(crate) fn place_step_hooks(conductor: &mut FrameConductor) -> bool {
    conductor.set_run_end_hook(LotKind::Step, step_run_end)
}

/// For the tests of the hosts: the next run of a closing node — a node of the template of every
/// step — panics, once.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
static PANIC_ONCE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// For the tests of the hosts: makes the next run of a node of the template of a step — its
/// closing node — panic, once, so that a test plays a panic of the engine from end to end.
/// Asked until the guard falls: a panic not played by then is not left for another test.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
#[must_use = "the panic is asked only while the guard lives"]
pub fn panic_a_template_node_once() -> TemplatePanicAsked {
    PANIC_ONCE.store(true, core::sync::atomic::Ordering::SeqCst);
    TemplatePanicAsked(())
}

/// For the tests of the hosts: a panic of a node of the template asked, taken back when it falls.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub struct TemplatePanicAsked(());

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
impl Drop for TemplatePanicAsked {
    fn drop(&mut self) {
        PANIC_ONCE.store(false, core::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;
    use t3dd_ecs::spatial::{SPATIAL_RESOURCES, SPATIAL_TYPES};
    use t3dd_ecs::{TypeRegistry, World};

    use super::*;
    use crate::publish::Publication;
    use crate::step::PublishPolicy;

    /// A graph of steps without a publication (the types of the placements gone with a module)
    /// lets go the publication the lot held, so that no trim walks the cases of a publication
    /// gone (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md`
    /// `010-reglages.md` A71).
    #[test]
    fn a_graph_without_a_publication_lets_the_one_held_go() -> Outcome {
        let mut types = TypeRegistry::new();
        types.declare(&SPATIAL_TYPES);
        types.declare_resources(&SPATIAL_RESOURCES);
        types.declare(&crate::publish::DISPLAY_SET_TYPES);
        let world = World::new(&types.freeze()?, &t3dd_ecs::test_support::test_rules())?;
        let cases = core::num::NonZeroU32::MIN;
        let publication =
            Publication::of(world.types(), world.id(), PublishPolicy::EveryStep, cases)?
                .ok_or("a world that publishes")?
                .feed();
        let mut lot = crate::step::tests::step_lot(world);
        hold_publication(&mut lot, Some(&publication));
        assert!(
            lot.publication
                .as_ref()
                .is_some_and(|held| Arc::ptr_eq(held, &publication))
        );
        hold_publication(&mut lot, None);
        assert!(lot.publication.is_none(), "the publication gone is let go");
        Ok(())
    }
}
