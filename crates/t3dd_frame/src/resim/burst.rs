//! Node 1 of the graph that plays steps again (`graph`): the commands the systems `predicted` sent at
//! the step before, then the game actions the journal kept for the step; no input, no call, no
//! setting, no answer. The step opens at the clock it was first played at.

use std::sync::Arc;

use t3dd_command::Registry;
use t3dd_ecs::change::{VersionRange, WorldVersion};
use t3dd_ecs::{ResourceKey, WorldId};
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use super::codes::NO_ROLLBACK_WINDOW;
use crate::clock::SimClock;
use crate::family::FamilyReads;
use crate::publish::PublishFeed;
use crate::step::{fault, lot_of};

/// Node 1 of a step played again in the world `world`, whose graph has `nodes` nodes.
pub(crate) struct ReplayBoundary {
    pub(crate) world: WorldId,
    pub(crate) registry: Option<Arc<Registry>>,
    pub(crate) clock: Option<ResourceKey>,
    pub(crate) families: Option<FamilyReads>,
    pub(crate) publication: Option<Arc<PublishFeed>>,
    pub(crate) nodes: u32,
}

impl ExclusiveTask for ReplayBoundary {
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
        let (tick, track) = (lot.plan.first, lot.track());
        let opened = lot
            .control
            .rewind
            .as_deref_mut()
            .and_then(|rewind| rewind.play_again(tick))
            .ok_or(TaskFault {
                code: NO_ROLLBACK_WINDOW,
            })?;
        crate::effects::judge(&mut lot.world, lot.plan.anchor.rate).map_err(fault)?;
        if let Some(registry) = &self.registry {
            lot.boundary
                .play_again(registry, &mut lot.world, (tick, track))
                .map_err(fault)?;
        }
        if let Some(publication) = &self.publication {
            if lot.publishes_from()
                && let (Some(resume), _) = lot.take_publish_from(false)
            {
                publication.start_from(resume);
                if let Some(slot) = lot.slot.as_mut() {
                    slot.note_resumed(resume);
                }
            }
            publication.follow(&lot.world, lot.plan.ticks, lot.slot.is_some())?;
        }
        let boundary = lot.world.version();
        let version = ctx.version();
        let step = VersionRange {
            start: WorldVersion(version.saturating_add(1)),
            end: WorldVersion(version.saturating_add(u64::from(self.nodes))),
        };
        lot.world.open_step(step, opened.time).map_err(fault)?;
        crate::effects::opened(&mut lot.world, tick, true);
        if let Some(Ok(mut clock)) = self
            .clock
            .map(|key| lot.world.resource_mut_at::<SimClock>(key))
        {
            *clock = opened.clock;
        }
        lot.step_clock = opened.clock;
        if let Some(families) = &self.families {
            families.open(
                &mut lot.world,
                (opened.clock, opened.step_ns),
                boundary,
                None,
            );
        }
        Ok(ExclusiveOutcome::Continue)
    }
}
