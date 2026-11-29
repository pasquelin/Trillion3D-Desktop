//! Node 1 of the step, the boundary and the clock (`docs/design/frame.md` §3.7, amendment 7
//! point 2): exclusive, the root of the graph. At the version of the boundary, out of a step:
//! the buffers of settings the mailbox received go to the dated queue, as many as it holds
//! without growing, dated at the step of this boundary at the earliest; in a lot that opens the
//! step, the actions of a source the variant provides are applied;
//! the version of settings due at this step is applied to the world (step 1c) and its buffer
//! goes to the list of returns. Then, unless the lot has no step left — a pause, or a lot that
//! only applies settings — it opens the step one version past the boundary (step (f)) and
//! writes the clock of the step. A lot with no step ends here, the world out of a step.

use t3dd_ecs::change::{VersionRange, WorldVersion};
use t3dd_ecs::{World, WorldId};
use t3dd_settings::SettingsPublisher;
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use super::codes;
use super::on_world::lot_of;
use super::variant::ActionSource;
use crate::clock::{LotPlan, SimClock};
use crate::family::FamilyReads;
use crate::track::DatedItem;

/// Node 1 of the graph of a step of the world `world`, whose graph has `nodes` nodes.
pub(crate) struct BoundaryNode {
    pub(crate) world: WorldId,
    pub(crate) actions: ActionSource,
    /// What node 1 reads of the settings of the families, when the graph holds a system of a
    /// family: node 1 opens their step.
    pub(crate) families: Option<FamilyReads>,
    pub(crate) nodes: u32,
}

/// The fault of an error of the world.
#[inline]
pub(crate) fn fault(error: t3dd_ecs::EcsError) -> TaskFault {
    use t3dd_base::HasErrorCode;
    TaskFault { code: error.code() }
}

impl ExclusiveTask for BoundaryNode {
    fn run(
        &self,
        ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let lot = lot_of(input)?;
        if lot.world.id() != self.world {
            return Err(TaskFault {
                code: t3dd_ecs::codes::RUN_WRONG_WORLD,
            });
        }
        // The step of this boundary: the plan of the lot counts its steps down as they close.
        let tick = lot.plan.first;
        // The buffers delivered while the track was home, at this step at the earliest: the
        // first step of the lot, since nothing fills the mailbox while the lot is out. As many
        // as the dated queue holds without growing; the rest wait in the mailbox for the next
        // lot, dated at its first step (amendment 13 point 79). An empty mailbox costs the room
        // of the queue and the read of its own length.
        while lot.queue.free() > 0
            && let Some((delta, at)) = lot.mailbox.pop()
        {
            lot.queue.push_settings(delta, at.max(tick));
        }
        // Step (a′): the actions of the step, only in a lot that opens it; a lot with no step
        // feeds nothing, and the actions of step k wait for the lot that opens k.
        if lot.plan.ticks > 0
            && let ActionSource::Provided(feed) = &self.actions
        {
            feed.feed(&mut lot.world, tick)?;
        }
        // Step 1c: what is due at this step, in the order it was dated; each buffer applied
        // goes back with the lot. The list of returns holds twice the mailbox, so it has room:
        // a full one is a fault, never a version put off in silence.
        while lot.queue.next_at().is_some_and(|at| at <= tick) {
            if lot.returns.free() == 0 {
                return Err(TaskFault {
                    code: codes::RETURNS_FULL,
                });
            }
            let Some(entry) = lot.queue.pop_due(tick) else {
                break;
            };
            match entry.item {
                DatedItem::Settings(mut delta) => {
                    lot.world.apply_delta(&mut delta);
                    // A free place was read just above: the push holds.
                    let _ = lot.returns.push(delta);
                }
            }
        }
        // The pause is decided before the step opens: no step is left to play, the world
        // stays out of a step and the run ends.
        if lot.plan.ticks == 0 {
            return Ok(ExclusiveOutcome::EndRun);
        }
        // Step (f): one version past the boundary, which no step holds, up to the last node.
        let version = ctx.version();
        let step = VersionRange {
            start: WorldVersion(version.saturating_add(1)),
            end: WorldVersion(version.saturating_add(u64::from(self.nodes))),
        };
        let time = t3dd_ecs::StepTime {
            tick,
            anchor: lot.plan.anchor,
            variable_step: lot.plan.variable_ns.is_some(),
        };
        lot.world.open_step(step, time).map_err(fault)?;
        // A step after another closed in the slot (of this lot, or of the lot before whose slot
        // this one continues): when the clock in the world is the previous step's, only its end
        // is computed (one division per step, `LotPlan::clock_after`).
        let later = lot
            .slot
            .as_ref()
            .is_some_and(|slot| !slot.segment_ends().is_empty());
        let clock = write_clock(&mut lot.world, &lot.plan, later);
        if let Some(families) = &self.families {
            families.open(&mut lot.world, clock, lot.plan.step.duration_ns);
        }
        Ok(ExclusiveOutcome::Continue)
    }
}

/// Writes the clock of the step, in a world that holds it (`STEP_RESOURCES`): after the clock
/// of the previous step when `later` says it is one of this lot, from the plan otherwise.
#[inline]
fn write_clock(world: &mut World, plan: &LotPlan, later: bool) -> SimClock {
    let Ok(mut held) = world.resource_mut::<SimClock>() else {
        return plan.clock(0);
    };
    let previous = *held;
    let clock = if later && previous.tick.0.checked_add(1) == Some(plan.first.0) {
        plan.clock_after(previous)
    } else {
        plan.clock(0)
    };
    *held = clock;
    clock
}
