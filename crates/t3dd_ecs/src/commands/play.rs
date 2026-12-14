//! The world a game action writes (DEC-136, docs/design/ecs.md §3.17): what the handler of a
//! command `play = input` reaches through its `PlayCtx`. In a world in `remote`, whose
//! authority is on another machine, a value written on an entity of another machine that is
//! not predicted here is refused, counted (`authority_refused` of `world.status`) and said in
//! the journal, as the node of plan refuses the deferred changes: the authority's value
//! stands. In a world in `off`, nothing is read beyond one comparison.

use t3dd_command::{CommandError, PlayCtx};

use crate::commands::reach::{refused, write_world};
use crate::deferred::AuthorityCheck;
use crate::entity::EntityHandle;
use crate::entity::world::World;
use crate::registry::decl::Component;

/// The world a game action writes, its values checked against the authority.
pub struct PlayWorld<'w> {
    world: &'w mut World,
}

impl<'w> PlayWorld<'w> {
    /// The world of the track of `ctx`: `unavailable` when the track lends no world of this
    /// crate.
    pub fn of(ctx: &'w mut PlayCtx<'_>) -> Result<Self, CommandError> {
        Ok(Self {
            world: write_world(ctx.world())?,
        })
    }

    /// Gives `entity` the component `value`, a component it already has replaced: `Ok(true)`
    /// when written, `Ok(false)` when the world, in `remote`, refused it for an entity of
    /// another machine not predicted here (counted and said).
    ///
    /// # Errors
    ///
    /// The refusals of the world: an entity that no longer exists (`stale_reference`), a type
    /// it does not declare.
    pub fn insert<T: Component>(
        &mut self,
        entity: EntityHandle,
        value: T,
    ) -> Result<bool, CommandError> {
        if self.foreign(entity)? {
            self.world.apply.counters.authority_refused = self
                .world
                .apply
                .counters
                .authority_refused
                .saturating_add(1);
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                t3dd_journal::joined_text!(
                    crate::deferred::AUTHORITY_REFUSED_LINE,
                    t3dd_journal::CODE_SEPARATOR,
                    "a game action wrote an entity of another machine; the authority's value stands"
                )
            );
            return Ok(false);
        }
        self.world.insert_now(entity, value).map_err(refused)?;
        Ok(true)
    }

    /// Whether `entity` belongs to another machine and is not predicted here, in a world in
    /// `remote`; false in `off`, without a read.
    fn foreign(&self, entity: EntityHandle) -> Result<bool, CommandError> {
        if self.world.authority_check() != AuthorityCheck::Remote {
            return Ok(false);
        }
        let local = self.world.local_machine();
        Ok(self
            .world
            .cells
            .owner_of(entity)
            .map_err(refused)?
            .is_some_and(|(owner, predicted)| owner != local && !predicted))
    }
}
