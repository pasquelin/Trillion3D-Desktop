//! The commands and the topic of the going back (docs/design/ecs.md §9, amendment 75 point 7):
//! a set of its own, `SET`, which the list of the sets of the world adds under the option
//! (`commands::inscribed_sets`): `world.rollback.status` and the topic `world.rolled_back`.

use t3dd_base::{TickIndex, TrackId};
use t3dd_command::{InvocationId, Registry};

use crate::entity::world::World;

/// What `world.rollback.status` says of a world: its window, its floor and why, its newest
/// step, the bytes it holds, the goings back made.
#[t3dd_command::command_result]
#[reflect(name = "world.rollback_status_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RollbackStatusResult {
    /// The steps the world keeps; 0 when it captures nothing.
    pub window: u32,
    /// The entities it follows: `all` or `marked`.
    #[reflect(trusted)]
    pub scope: String,
    /// The oldest step it can still go back to.
    pub floor: u64,
    /// Why the floor is there: `start`, `window`, `memory`, `service_batch` (a step older is
    /// refused with `ecs.rollback_before_load`) or `left_whole` (likewise, the world named).
    #[reflect(trusted)]
    pub floor_reason: String,
    /// The newest step photographed.
    pub newest: u64,
    /// The bytes of the shadows, of the segments and of the graveyard, by their room.
    pub bytes: u64,
    /// The part of `ecs.rollback.max_bytes` of this world.
    pub share_bytes: u64,
    /// The goings back made.
    pub restores: u64,
    /// The steps the last going back undid.
    pub last_depth: u64,
    /// How long the last going back took, in nanoseconds.
    pub last_nanos: u64,
    /// The steps the bound of the memory gave back.
    pub given_back: u64,
    /// The entities whose switch a going back older than the step it was turned on at took
    /// off.
    pub unmarked_before_floor: u64,
}

#[t3dd_command::command_set(markers)]
mod set {
    use t3dd_command::{CommandError, NoArgs, ObserveCtx};

    use super::RollbackStatusResult;
    use crate::commands::read_cells;
    use crate::registry::error::codes::BUSY;

    /// The window, the floor and the newest step of the going back of the world.
    ///
    /// Its floor says why it is there, its bytes what the photos hold, and the goings back made
    /// how deep and how long the last was. The window is zero for a world that captures nothing (the world of authority, solo or
    /// server). The floor is the oldest step a going back reaches: a step older is refused,
    /// `ecs.rollback_too_old`, or `ecs.rollback_before_load` past a batch of a service. Read
    /// from numbers the world keeps: no walk.
    #[command(
        name = "world.rollback.status",
        effect = observe,
        idempotent,
        errors(BUSY),
        example(args = "{}"),
    )]
    fn world_rollback_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<RollbackStatusResult, CommandError> {
        let cells = read_cells(ctx.world())?;
        let status = cells.rollback.status();
        Ok(RollbackStatusResult {
            window: status.window,
            scope: match status.scope {
                crate::rollback::RollbackScope::All => "all",
                crate::rollback::RollbackScope::Marked => "marked",
            }
            .to_owned(),
            floor: status.floor.0,
            floor_reason: cells.rollback.floor_reason_name().to_owned(),
            newest: status.newest.0,
            bytes: status.bytes,
            share_bytes: status.share_bytes,
            restores: status.restores,
            last_depth: status.last_depth,
            last_nanos: status.last_nanos,
            given_back: status.given_back,
            unmarked_before_floor: status.unmarked_before_floor,
        })
    }

    /// A world went back to an earlier step.
    ///
    /// `{from, to, changes}`: the newest step before, the step it is at now, the changes the
    /// going back made (rows given back, births undone, entities brought back, components
    /// taken off or given back, resources, switches).
    #[event_topic(name = "world.rolled_back")]
    pub type RolledBack;
}

pub use set::markers::*;
pub use set::{ROLLED_BACK, SET};

impl World {
    /// Says the last going back not yet said, `world.rolled_back {from, to, changes}`, when the
    /// topic has a reader: called by the track after the node that went back, as
    /// `World::tell_structure` is at the end of node 1. Whether an event was emitted.
    pub fn tell_rolled_back(
        &mut self,
        registry: &Registry,
        track: TrackId,
        tick: TickIndex,
    ) -> bool {
        let state = &mut self.rollback;
        if state.told == state.restores {
            return false;
        }
        state.told = state.restores;
        let Some(topic) = registry.topic(ROLLED_BACK.name) else {
            return false;
        };
        let last = state.last;
        let said = [last.from.0, last.to.0, last.changes()];
        let mut words = [0_u64; t3dd_command::EVENT_PAYLOAD_WORDS];
        if let Some(slot) = words.get_mut(..said.len()) {
            slot.copy_from_slice(&said);
        }
        registry.emit(topic, track, tick, InvocationId::NONE, words)
    }
}
